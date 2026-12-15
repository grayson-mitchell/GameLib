//! The Rust replay of `golden/parsers` (92-11 recorded the cases from `GOGGame.onInstallOrUpdateOutput` and
//! `createGogResumeBaselines` over the real gogdl transcripts): the chunk-stateful progress parser and the resume fold.
//!
//! Each case is a list of runs on one game; each step carries the pipe and the text the parser was handed, so this
//! replay needs no fragmentation of its own. Per step it compares what the TS did: `parsed` (`parseGogdlProgress`), the
//! `progressUpdate` message and the `progressUpdate-<app>` bus emit (the payload `ChunkOutcome::payload` builds), the
//! `Progress for` log line and `held`, the progress the parser still holds. The parser state carries across the runs of
//! a case, as the TS game instance did, and one `ResumeBaselines` is shared by every game of the case.
//!
//! The goldens write a number JSON cannot hold (`Infinity`, `NaN`) as its name and drop an `undefined` field; the
//! replay decodes the same way, and a JSON payload prints a non-finite number as `null` (`JSON.stringify`).
//!
//! The golden does not record which game a run was on or whether the run began after the baseline was cleared; the
//! oracle's case table does (`parsers.oracle.test.ts`, `carry-over--two-apps` and `carry-over--cleared-between-runs`),
//! so `RUN_APPS` and `CLEARS_BEFORE` repeat it here, and a payload or log line naming the wrong game fails the
//! comparison.

use gamelib_core::process::Pipe as CorePipe;
use gamelib_gog::parse::js;
use gamelib_gog::parse::progress::{
    parse_gogdl_progress, Action, Pending, ProgressState, ResumeBaselines,
};
use gamelib_gog::testing::{
    assert_floor, fragment, golden_cases, golden_cases_in, golden_dir, list_transcript_ids,
    load_transcript_named, manifest_of, Fragmentation, Pipe,
};
use serde_json::{json, Value};
use std::path::Path;

mod parser_deltas;

/// The count of cases this file replays; the committed `MANIFEST.json` floor must equal it.
const PARSERS_FLOOR: usize = 105;

const APP: &str = "1313144493";
const SECOND_APP: &str = "1313144494";
const TITLE: &str = "Capture Title";

/// The game of each run of a case, where it is not the case's own `app` (the oracle's `run.app`).
const RUN_APPS: &[(&str, &[&str])] = &[("carry-over--two-apps", &[APP, SECOND_APP, APP])];

/// The runs that began after the game's resume baseline was cleared (the oracle's `before: 'clear-resume-baseline'`).
const CLEARS_BEFORE: &[(&str, &[usize])] = &[("carry-over--cleared-between-runs", &[1])];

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

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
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

fn compare_pending(pending: &Pending, want: &Value) -> Result<(), String> {
    let want = want.as_object().ok_or("held is not an object")?;
    for key in want.keys() {
        check(
            ["bytes", "eta", "percent", "diskSpeed", "downSpeed"].contains(&key.as_str()),
            || format!("held has an unknown key {key}"),
        )?;
    }
    check(
        want["bytes"].as_str() == Some(pending.bytes.as_str()),
        || format!("held bytes {:?}, want {}", pending.bytes, want["bytes"]),
    )?;
    check(want["eta"].as_str() == Some(pending.eta.as_str()), || {
        format!("held eta {:?}, want {}", pending.eta, want["eta"])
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
        check(equal, || format!("held {key} {have:?}, want {want:?}"))?;
    }
    Ok(())
}

/// What the parser did at one step: the strict `Progress:` read of the piece, the update it built (the payload both
/// channels carry), its log line and the fields it still holds.
pub struct StepTrace {
    pub parsed: Option<(f64, f64, f64)>,
    pub payload: Option<Value>,
    pub log: Option<String>,
    pub pending: Pending,
}

pub struct RunTrace {
    pub app: String,
    pub steps: Vec<StepTrace>,
    /// The updates the end of the run sent: a last line the pipe never ended, read as it is.
    pub at_the_end: Vec<Value>,
}

fn title_of(app: &str) -> String {
    if app == SECOND_APP {
        format!("Second {TITLE}")
    } else {
        TITLE.to_string()
    }
}

fn run_app<'a>(name: &str, run_at: usize, case_app: &'a str) -> &'a str {
    RUN_APPS
        .iter()
        .find(|(case, _)| *case == name)
        .and_then(|(_, apps)| apps.get(run_at).copied())
        .unwrap_or(case_app)
}

fn clears_before(name: &str, run_at: usize) -> bool {
    CLEARS_BEFORE
        .iter()
        .any(|(case, runs)| *case == name && runs.contains(&run_at))
}

/// Feeds a case's steps to the parser the way the TS game did (one state per game, one `ResumeBaselines` for the
/// case, the baseline cleared where the oracle cleared it) and records what it answered. No golden value is read but
/// the inputs: action, text.
pub fn drive(name: &str, case: &Value) -> Result<Vec<RunTrace>, String> {
    let case_app = case["app"].as_str().ok_or("case has no app")?;
    let mut baselines = ResumeBaselines::new();
    let mut states: Vec<(String, ProgressState)> = Vec::new();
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
        let app = run_app(name, run_at, case_app).to_string();
        if clears_before(name, run_at) {
            baselines.clear_resume_baseline(&app);
        }
        let slot = match states.iter().position(|(held, _)| *held == app) {
            Some(slot) => slot,
            None => {
                states.push((app.clone(), ProgressState::new()));
                states.len() - 1
            }
        };
        let state = &mut states[slot].1;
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
            let parsed = parse_gogdl_progress(text).map(|p| (p.percent, p.done, p.total));
            let pipe = match step["pipe"].as_str() {
                Some("stdout") => CorePipe::Stdout,
                Some("stderr") => CorePipe::Stderr,
                other => return Err(format!("run {run_at} step {step_at}: pipe {other:?}")),
            };
            let outcome = state.on_pipe_chunk(action, pipe, text, &mut baselines, &app);
            steps.push(StepTrace {
                parsed,
                payload: outcome.payload(&app),
                log: outcome.log_line(&title_of(&app)),
                pending: state.pending().clone(),
            });
        }
        let at_the_end = state
            .finish_run(action, &mut baselines, &app)
            .iter()
            .filter_map(|outcome| outcome.payload(&app))
            .collect();
        runs.push(RunTrace {
            app,
            steps,
            at_the_end,
        });
    }
    Ok(runs)
}

fn compare_parsed(have: Option<(f64, f64, f64)>, want: &Value) -> Result<(), String> {
    match (have, want) {
        (None, Value::Null) => Ok(()),
        (Some((percent, done, total)), Value::Object(_)) => {
            for (key, got) in [("percent", percent), ("done", done), ("total", total)] {
                let wanted = number(&want[key])?;
                check(same(got, wanted), || {
                    format!("parsed {key} {got}, want {wanted}")
                })?;
            }
            Ok(())
        }
        (have, want) => Err(format!("parsed {have:?}, want {want}")),
    }
}

/// One step of a trace against what the TS recorded at it.
fn compare_step(step: &Value, got: &StepTrace, app: &str) -> Result<(), String> {
    compare_parsed(got.parsed, &step["parsed"])?;
    match &got.payload {
        None => {
            check(
                step.get("progressUpdate").is_none()
                    && step.get("bus").is_none()
                    && step.get("log").is_none(),
                || "nothing to send, but the golden sent an update".to_string(),
            )?;
        }
        Some(payload) => {
            let want = wire_payload(
                step.get("progressUpdate")
                    .ok_or("an update was built, the golden has none")?,
            )?;
            check(*payload == want, || {
                format!("payload {payload}, want {want}")
            })?;
            let bus = step.get("bus").ok_or("the golden has no bus emit")?;
            check(
                bus["event"] == json!(format!("progressUpdate-{app}")),
                || format!("bus event {}", bus["event"]),
            )?;
            check(wire_payload(&bus["payload"])? == want, || {
                "bus payload".to_string()
            })?;
            let log = got.log.as_deref().ok_or("an update has a log line")?;
            check(step["log"].as_str() == Some(log), || {
                format!("log {log:?}, want {}", step["log"])
            })?;
        }
    }
    compare_pending(&got.pending, &step["held"])
}

/// A step that differs from the recording: `(run, step, what)`.
type StepError = (usize, usize, String);

/// Every step of a trace that differs from the recording, as a [`StepError`], in order; and the number of steps
/// looked at. A run whose end sent an update, or whose step count differs, is one entry at step 0.
fn step_errors(case: &Value, trace: &[RunTrace]) -> Result<(Vec<StepError>, usize), String> {
    let (mut errors, mut looked) = (Vec::new(), 0);
    for (run_at, (run, traced)) in case["runs"]
        .as_array()
        .ok_or("case has no runs")?
        .iter()
        .zip(trace)
        .enumerate()
    {
        let steps = run["steps"].as_array().ok_or("run has no steps")?;
        if !traced.at_the_end.is_empty() {
            errors.push((
                run_at,
                steps.len(),
                format!("the end of the run sent {:?}", traced.at_the_end),
            ));
        }
        if steps.len() != traced.steps.len() {
            errors.push((
                run_at,
                0,
                format!("{} steps traced of {}", traced.steps.len(), steps.len()),
            ));
            continue;
        }
        for (step_at, (step, got)) in steps.iter().zip(&traced.steps).enumerate() {
            if let Err(what) = compare_step(step, got, &traced.app) {
                errors.push((run_at, step_at, what));
            }
            looked += 1;
        }
    }
    Ok((errors, looked))
}

/// Compares a trace to what the TS recorded; `Ok` carries the number of steps compared, `Err` the first difference.
pub fn compare(case: &Value, trace: &[RunTrace]) -> Result<usize, String> {
    let (errors, looked) = step_errors(case, trace)?;
    match errors.first() {
        None => Ok(looked),
        Some((run_at, step_at, what)) => Err(format!("run {run_at} step {step_at}: {what}")),
    }
}

/// Replays one case against the golden; `Ok` carries the number of steps compared.
pub fn replay(name: &str, case: &Value) -> Result<usize, String> {
    compare(case, &drive(name, case)?)
}

fn case_named(name: &str) -> Value {
    golden_cases("parsers")
        .into_iter()
        .find(|(case, _)| case == name)
        .unwrap_or_else(|| panic!("golden/parsers has no case {name}"))
        .1
}

const TRACER: &str = "progress--install-capture-title--recorded";

/// The step a golden first holds a zero that the TS then lost (`golden_loses_a_zero`'s pair, second step).
fn first_lost_zero_step(case: &Value) -> Option<(usize, usize)> {
    for (run_at, run) in case["runs"].as_array().into_iter().flatten().enumerate() {
        let steps = run["steps"].as_array().map_or(&[][..], Vec::as_slice);
        for (at, pair) in steps.windows(2).enumerate() {
            if zero_lost_between(&pair[0], &pair[1]) {
                return Some((run_at, at + 1));
            }
        }
    }
    None
}

/// The tracer (D-13): the real install transcript, through the Rust progress parser, equals the TS golden: every
/// strict read, the held fields, and the same updates, log lines and bus emits at the same chunks, up to the first step
/// a delta changes. Each delta the tracer is named by is checked on its own (`every_case_replays_...`); here the first
/// difference from the recording must be the step the zero delta's premise first shows (`first_lost_zero_step`), so
/// nothing but a named delta moves it, and every update before it is equal.
#[test]
fn tracer_real_download_matches_the_ts_golden() {
    let case = case_named(TRACER);
    assert_eq!(case["runs"][0]["source"], "real");
    let trace = drive(TRACER, &case).expect("the tracer drives");
    let (errors, looked) = step_errors(&case, &trace).expect("the tracer compares");
    let first = errors.first().map(|(run, step, _)| (*run, *step));
    assert_eq!(
        first,
        first_lost_zero_step(&case),
        "the first difference is where the zero delta first applies: {errors:?}"
    );
    let diverges_at = first.map_or(usize::MAX, |(_, step)| step);
    // The strict reads equal everywhere; the updates before the divergence equal, and there is one.
    assert!(
        errors
            .iter()
            .all(|(_, _, what)| !what.starts_with("parsed")),
        "{errors:?}"
    );
    let steps = case["runs"][0]["steps"].as_array().expect("steps");
    let equal_updates = steps[..diverges_at.min(steps.len())]
        .iter()
        .filter(|step| step.get("progressUpdate").is_some())
        .count();
    assert!(
        equal_updates > 0,
        "an update equals the golden before the divergence"
    );
    println!(
        "tracer compared {looked} steps, {equal_updates} update(s) equal, first delta at step {diverges_at}"
    );
}

/// 82 D-05: each comparison is proved able to fail, by planting one mismatch in a copy of a case: at the first
/// emitting step, which is before the tracer's first difference, so the comparison must name that step.
#[test]
fn a_planted_mismatch_in_a_copy_of_the_tracer_fails_the_replay() {
    let case = case_named(TRACER);
    let emitting = case["runs"][0]["steps"]
        .as_array()
        .and_then(|steps| steps.iter().position(|s| s.get("progressUpdate").is_some()))
        .expect("the case emits");
    let trace = drive(TRACER, &case).expect("drives");
    let unedited = step_errors(&case, &trace).expect("compares").0;
    assert!(
        unedited.iter().all(|(_, step, _)| *step > emitting),
        "nothing differs up to the emitting step"
    );
    let plant = |edit: &dyn Fn(&mut Value)| {
        let mut copy = case.clone();
        edit(&mut copy["runs"][0]["steps"][emitting]);
        step_errors(&copy, &trace)
            .expect("compares")
            .0
            .first()
            .map(|(run, step, _)| (*run, *step))
    };
    let caught = Some((0, emitting));
    assert_eq!(
        plant(&|s| s["progressUpdate"]["progress"]["percent"] = json!(99.99)),
        caught,
        "percent"
    );
    assert_eq!(
        plant(&|s| s["progressUpdate"]["progress"]["eta"] = json!("99:99:99")),
        caught,
        "eta"
    );
    assert_eq!(
        plant(&|s| s["bus"]["event"] = json!("progressUpdate-other")),
        caught,
        "bus event"
    );
    assert_eq!(
        plant(&|s| s["log"] = json!("Progress for nobody")),
        caught,
        "log text"
    );
    assert_eq!(
        plant(&|s| s["held"]["bytes"] = json!("1.00MB")),
        caught,
        "held bytes"
    );
    assert_eq!(
        plant(&|s| s["parsed"] = json!(null)),
        caught,
        "the strict read"
    );
    assert_eq!(
        plant(&|s| {
            s.as_object_mut().map(|o| o.remove("progressUpdate"));
        }),
        caught,
        "a dropped update"
    );
}

// ---------------------------------------------------------------------------------------------------------
// The whole corpus at parity
// ---------------------------------------------------------------------------------------------------------

/// `createGogResumeBaselines` over a `resume--` case: the calls in order on one `ResumeBaselines`.
fn replay_resume(case: &Value) -> Result<usize, String> {
    let mut baselines = ResumeBaselines::new();
    let calls = case["calls"].as_array().ok_or("case has no calls")?;
    for (at, call) in calls.iter().enumerate() {
        let app = call["app"].as_str().ok_or("call has no app")?;
        match call["call"].as_str() {
            Some("clearResumeBaseline") => baselines.clear_resume_baseline(app),
            Some("resumeAdjustedPercent") => {
                let progress = parse_progress(&call["progress"])?;
                let got = baselines.resume_adjusted_percent(app, &progress);
                let want = number(&call["result"])?;
                check(same(got, want), || {
                    format!("call {at}: resumeAdjustedPercent {got}, want {want}")
                })?;
            }
            other => return Err(format!("call {at}: unknown call {other:?}")),
        }
    }
    Ok(calls.len())
}

fn parse_progress(value: &Value) -> Result<gamelib_gog::parse::progress::GogdlProgress, String> {
    Ok(gamelib_gog::parse::progress::GogdlProgress {
        percent: number(&value["percent"])?,
        done: number(&value["done"])?,
        total: number(&value["total"])?,
    })
}

/// Replays every case by what it holds: steps for a parser case, calls for a resume case. `Ok` carries
/// `(cases compared, steps and calls compared)`.
fn replay_all(cases: &[(String, Value)]) -> Result<(usize, usize), String> {
    let (mut compared, mut steps) = (0, 0);
    for (name, case) in cases {
        steps += match case["fn"].as_str() {
            // A case a delta names differs from the golden by design; `every_case_replays_the_golden_unless_a_delta_names_it`
            // holds it to the delta's own expectation.
            Some("onInstallOrUpdateOutput") if parser_deltas::any_names(name) => {
                drive(name, case).map(|runs| runs.iter().map(|run| run.steps.len()).sum::<usize>())
            }
            Some("onInstallOrUpdateOutput") => replay(name, case),
            Some("createGogResumeBaselines") => replay_resume(case),
            other => Err(format!("unknown fn {other:?}")),
        }
        .map_err(|e| format!("{name}: {e}"))?;
        compared += 1;
    }
    Ok((compared, steps))
}

/// The corpus of a directory is what its manifest says: the case count equals the cases on disk and the floor is
/// positive and within the count. `Ok` carries the manifest `(count, floor)`.
fn check_corpus(dir: &Path) -> Result<(usize, usize), String> {
    let cases = golden_cases_in(dir);
    let (count, floor) = manifest_of(dir);
    check(cases.len() == count, || {
        format!("{} cases on disk, the manifest counts {count}", cases.len())
    })?;
    check(floor > 0 && floor <= count, || {
        format!("the manifest floor {floor} is not within 1..={count}")
    })?;
    Ok((count, floor))
}

#[test]
fn golden_parsers_replays_every_recorded_case() {
    let dir = golden_dir("parsers");
    let (count, floor) = check_corpus(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        floor, PARSERS_FLOOR,
        "the manifest floor equals the floor this file carries"
    );
    assert_eq!(count, PARSERS_FLOOR, "the manifest count equals the floor");
    let cases = golden_cases("parsers");
    let (compared, steps) = replay_all(&cases).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        steps > 1000,
        "the cases carry real steps, not stubs: {steps}"
    );
    assert_floor("golden/parsers", compared, PARSERS_FLOOR);
}

/// Every transcript directory has its `progress--<dir>--recorded` case, and every run that names a transcript holds
/// exactly the pieces its recorded recipe cuts that transcript into: the corpus replays the real captures, not a
/// copy that drifted.
#[test]
fn every_transcript_has_its_case_and_its_pieces() {
    let cases = golden_cases("parsers");
    let names: Vec<&str> = cases.iter().map(|(name, _)| name.as_str()).collect();
    let transcripts = list_transcript_ids();
    assert!(transcripts.len() >= 57, "the transcripts were listed");
    for id in &transcripts {
        let want = format!("progress--{id}--recorded");
        assert!(names.contains(&want.as_str()), "{id} has no case {want}");
    }
    let mut runs_read = 0;
    for (name, case) in &cases {
        for (run_at, run) in case["runs"].as_array().into_iter().flatten().enumerate() {
            let recipe = &run["recipe"];
            if recipe.get("inline").is_some() {
                continue;
            }
            let transcript = load_transcript_named(run["transcript"].as_str().expect("transcript"));
            let mode = match recipe["fragment"].as_str() {
                Some("recorded") => Fragmentation::Recorded,
                Some("line") => Fragmentation::Line,
                Some("whole") => Fragmentation::Whole,
                Some("split-mid-line") => Fragmentation::SplitMidLine,
                other => panic!("{name} run {run_at}: fragment {other:?}"),
            };
            let pieces = fragment(&transcript.chunks, mode, recipe["crlf"] == true);
            let steps = run["steps"].as_array().expect("steps");
            assert_eq!(
                pieces.len(),
                steps.len(),
                "{name} run {run_at}: piece count"
            );
            for (at, (piece, step)) in pieces.iter().zip(steps).enumerate() {
                let pipe = if piece.pipe == Pipe::Stdout {
                    "stdout"
                } else {
                    "stderr"
                };
                assert_eq!(step["pipe"], pipe, "{name} run {run_at} step {at}");
                assert_eq!(
                    step["text"].as_str(),
                    Some(piece.text.as_str()),
                    "{name} run {run_at} step {at}"
                );
            }
            runs_read += 1;
        }
    }
    assert!(
        runs_read >= 87,
        "the transcript runs were read: {runs_read}"
    );
}

/// The pattern counts every transcript recorded (`parserMatchCounts`, `meta/gogRedact.ts`) equal what the Rust
/// patterns count in each pipe's text.
#[test]
fn every_transcript_pattern_count_matches_the_recorded_one() {
    let mut checked = 0;
    for id in list_transcript_ids() {
        let transcript = load_transcript_named(&id);
        let recorded = transcript.meta["parserMatchCounts"]
            .as_object()
            .unwrap_or_else(|| panic!("{id}: no parserMatchCounts"));
        for (pipe, label) in [(Pipe::Stdout, "stdout"), (Pipe::Stderr, "stderr")] {
            let text = transcript.pipe_text(pipe);
            for (key, count) in gamelib_gog::parse::progress::match_counts(&text) {
                let name = format!("{label}.{key}");
                let want = recorded
                    .get(&name)
                    .and_then(Value::as_u64)
                    .unwrap_or_else(|| panic!("{id}: no count {name}"));
                assert_eq!(count as u64, want, "{id}: {name}");
                checked += 1;
            }
        }
    }
    assert!(checked >= 57 * 12, "the counts were read: {checked}");
}

/// The corpus guards are proved able to fail, on tempdir copies: a manifest that counts a case that is not there, a
/// floor of zero, and one field edited in a case.
#[test]
fn a_tempdir_corpus_with_a_bad_manifest_or_one_edited_field_fails() {
    let source = golden_cases("parsers");
    let pick = |name: &str| {
        source
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no case {name}"))
            .1
            .clone()
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let write = |name: &str, case: &Value| {
        std::fs::write(
            dir.path().join(format!("{name}.json")),
            serde_json::to_vec(case).expect("serialises"),
        )
        .expect("writes");
    };
    let manifest = |count: usize, floor: usize| {
        std::fs::write(
            dir.path().join("MANIFEST.json"),
            json!({ "count": count, "floor": floor }).to_string(),
        )
        .expect("manifest writes");
    };
    write("resume--fold", &pick("resume--fold"));
    write(
        "boundary--zero-percent-refill",
        &pick("boundary--zero-percent-refill"),
    );
    manifest(2, 2);
    assert_eq!(check_corpus(dir.path()), Ok((2, 2)));
    let cases = golden_cases_in(dir.path());
    assert_eq!(replay_all(&cases).map(|(c, _)| c), Ok(2));

    manifest(3, 2);
    assert!(check_corpus(dir.path())
        .unwrap_err()
        .contains("2 cases on disk"));
    manifest(2, 0);
    assert!(check_corpus(dir.path()).is_err(), "a floor of zero");
    manifest(2, 3);
    assert!(check_corpus(dir.path()).is_err(), "a floor over the count");
    manifest(2, 2);

    // One field edited: a resume result, and a held field.
    let mut edited = pick("resume--fold");
    edited["calls"][2]["result"] = json!(50.80);
    write("resume--fold", &edited);
    let err = replay_all(&golden_cases_in(dir.path())).unwrap_err();
    assert!(err.contains("resume--fold"), "{err}");
    write("resume--fold", &pick("resume--fold"));
    let mut edited = pick("boundary--five-field-emit-and-reset");
    edited["runs"][0]["steps"][0]["held"]["eta"] = json!("00:00:08");
    write("boundary--five-field-emit-and-reset", &edited);
    let err = replay_all(&golden_cases_in(dir.path())).unwrap_err();
    assert!(err.contains("boundary--five-field-emit-and-reset"), "{err}");
}

// ---------------------------------------------------------------------------------------------------------
// The deltas (D-13 fix as you go): where Rust deliberately answers differently from the TS recording
// ---------------------------------------------------------------------------------------------------------

/// One delta: its key in `golden/parsers/deltas.json`, and what the fixed parser must do on each case it names. The
/// expectation reads the golden for the TS premise (the recorded steps show the quirk) and the trace for the fix; the
/// expected values are written here, not recorded, because the TS that recorded them is the thing being fixed.
struct Delta {
    key: &'static str,
    expect: fn(&str, &Value, &[RunTrace]) -> Result<(), String>,
}

const DELTAS: &[Delta] = &[
    Delta {
        key: "gog-progress-whole-lines",
        expect: expect_whole_lines,
    },
    Delta {
        key: "gog-progress-zero-is-a-value",
        expect: expect_zero_is_a_value,
    },
    Delta {
        key: "gog-progress-last-match-wins",
        expect: expect_last_match_wins,
    },
    Delta {
        key: "gog-progress-fresh-state-per-run",
        expect: expect_fresh_state_per_run,
    },
];

impl RunTrace {
    fn payloads(&self) -> Vec<&Value> {
        self.steps
            .iter()
            .filter_map(|step| step.payload.as_ref())
            .collect()
    }
}

/// The same text of each run, re-cut at line ends: one step per line, in the order the lines were completed, and what a
/// pipe still holds at the end of the run (stdout's, then stderr's) as a last step.
fn recut_into_lines(case: &Value) -> Value {
    let mut recut = case.clone();
    for run in recut["runs"].as_array_mut().into_iter().flatten() {
        let mut steps = Vec::new();
        let mut held = [String::new(), String::new()];
        for step in run["steps"].as_array().into_iter().flatten() {
            let at = usize::from(step["pipe"] == "stderr");
            held[at].push_str(step["text"].as_str().unwrap_or(""));
            while let Some(newline) = held[at].find('\n') {
                let rest = held[at].split_off(newline + 1);
                let line = std::mem::replace(&mut held[at], rest);
                steps.push(json!({ "pipe": step["pipe"], "text": line }));
            }
        }
        for (at, pipe) in ["stdout", "stderr"].into_iter().enumerate() {
            if !held[at].is_empty() {
                steps.push(json!({ "pipe": pipe, "text": held[at] }));
            }
        }
        run["steps"] = Value::Array(steps);
    }
    recut
}

/// Output cut in the middle of a line reads as the same output cut at line ends: the updates of a case are the updates
/// its own text sends one line per piece, and there are some where the TS sent fewer (a field cut in two was read as
/// two halves, and lost).
fn expect_whole_lines(name: &str, case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    let lines = drive(name, &recut_into_lines(case))?;
    let mut sent = 0;
    for (run_at, (have, want)) in trace.iter().zip(&lines).enumerate() {
        check(have.payloads() == want.payloads(), || {
            format!(
                "run {run_at}: {} updates, the line-by-line text sends {}",
                have.payloads().len(),
                want.payloads().len()
            )
        })?;
        check(
            have.at_the_end.is_empty() && want.at_the_end.is_empty(),
            || format!("run {run_at}: the end of the run sent an update"),
        )?;
        sent += want.payloads().len();
    }
    // The premise: the TS was handed pieces that stop inside a line, and read each half on its own; the line-by-line
    // text sends at least what the golden sent.
    let mut golden_updates = 0;
    let mut cut_pieces = 0;
    for run in case["runs"].as_array().into_iter().flatten() {
        let steps = run["steps"].as_array().map_or(&[][..], Vec::as_slice);
        for (at, step) in steps.iter().enumerate() {
            golden_updates += usize::from(step.get("progressUpdate").is_some());
            let ends_line = step["text"].as_str().is_some_and(|t| t.ends_with('\n'));
            // A piece that does not end its line is a cut one, unless nothing follows it on its pipe.
            let more_on_pipe = steps[at + 1..]
                .iter()
                .any(|next| next["pipe"] == step["pipe"]);
            cut_pieces += usize::from(!ends_line && more_on_pipe);
        }
    }
    check(cut_pieces > 0, || {
        "the golden has no piece cut inside a line".to_string()
    })?;
    check(golden_updates <= sent, || {
        format!("the golden sent {golden_updates} updates, more than the line-by-line {sent}")
    })
}

/// The fields the TS refilled when they were 0.
const ZERO_FIELDS: [&str; 3] = ["percent", "downSpeed", "diskSpeed"];

/// What a golden step holds for `field` once the call is done: the value the update carried when one went out (the
/// held fields are reset then), the held value otherwise.
fn golden_value_after(step: &Value, field: &str) -> Option<f64> {
    match step.get("progressUpdate") {
        Some(update) => number(&update["progress"][field]).ok(),
        None => step["held"].get(field).and_then(|v| number(v).ok()),
    }
}

/// The premise of `gog-progress-zero-is-a-value`, read from the golden alone: some step held a zero in `field`, sent
/// no update, and the next step of the run did not still hold that zero (it was read again and replaced, or lost).
fn golden_loses_a_zero(case: &Value) -> bool {
    first_lost_zero_step(case).is_some()
}

/// Whether `before` holds a zero (and sent no update) that `after` does not still hold.
fn zero_lost_between(before: &Value, after: &Value) -> bool {
    ZERO_FIELDS.iter().any(|field| {
        before.get("progressUpdate").is_none()
            && before["held"].get(*field).and_then(|v| number(v).ok()) == Some(0.0)
            && golden_value_after(after, field) != Some(0.0)
    })
}

/// `field` of a traced step, as above.
fn traced_value_after(step: &StepTrace, field: &str) -> Option<f64> {
    if let Some(payload) = &step.payload {
        return payload["progress"][field].as_f64();
    }
    match field {
        "percent" => step.pending.percent,
        "downSpeed" => step.pending.down_speed,
        _ => step.pending.disk_speed,
    }
}

/// A percent of 0 and a speed of 0 are values: once a step holds one and sends no update, the next step of the run
/// still holds that same 0 (or sends it).
fn expect_zero_is_a_value(name: &str, case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    check(golden_loses_a_zero(case), || {
        format!("{name}: the golden never loses a zero, so the delta names no real difference")
    })?;
    for (run_at, run) in trace.iter().enumerate() {
        for (at, pair) in run.steps.windows(2).enumerate() {
            for field in ZERO_FIELDS {
                let held_zero =
                    pair[0].payload.is_none() && traced_value_after(&pair[0], field) == Some(0.0);
                if held_zero {
                    check(traced_value_after(&pair[1], field) == Some(0.0), || {
                        format!(
                            "run {run_at} step {}: the held {field} of 0 was not kept",
                            at + 1
                        )
                    })?;
                }
            }
        }
    }
    Ok(())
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

/// The last `Downloaded: <n> MiB` figure of a chunk as the parser keeps it (`<n>MB`), by plain text search.
fn last_downloaded(chunk: &str) -> Option<String> {
    chunk
        .rmatch_indices("Downloaded: ")
        .find_map(|(at, marker)| {
            let rest = &chunk[at + marker.len()..];
            let figure = rest.split(' ').next().filter(|f| !f.is_empty())?;
            let ends_in_mib = rest[figure.len()..].starts_with(" MiB");
            let plain = !figure.chars().any(char::is_whitespace);
            (ends_in_mib && plain).then(|| format!("{figure}MB"))
        })
}

/// One step as the last-match rule reads it: the pipe, the text, whether an update went out at it, and the ETA and
/// bytes it held (or sent) once it was done.
struct LastMatchStep<'a> {
    stderr: bool,
    text: &'a str,
    sent: bool,
    after: (String, String),
}

/// The first `(run, step)` at which `runs` hold a different ETA or bytes than the last-match rule gives, as the rule
/// reads the text: `hold_tails` reads whole lines only (the whole-lines fix), otherwise every piece is a chunk of its
/// own; `carry` keeps what a run left pending for the next one (the TS did).
fn first_step_off_last_match(
    runs: &[Vec<LastMatchStep<'_>>],
    hold_tails: bool,
    carry: bool,
) -> Option<(usize, usize)> {
    let (mut eta, mut bytes) = (String::new(), String::new());
    for (run_at, steps) in runs.iter().enumerate() {
        if !carry {
            (eta, bytes) = (String::new(), String::new());
        }
        let mut tails = [String::new(), String::new()];
        for (at, step) in steps.iter().enumerate() {
            let whole = if hold_tails {
                let tail = &mut tails[usize::from(step.stderr)];
                tail.push_str(step.text);
                match tail.rfind('\n') {
                    Some(end) => {
                        let complete = tail[..=end].to_string();
                        tail.drain(..=end);
                        complete
                    }
                    None => String::new(),
                }
            } else {
                step.text.to_string()
            };
            eta = last_eta(&whole).unwrap_or(eta);
            bytes = last_downloaded(&whole).unwrap_or(bytes);
            if (eta.clone(), bytes.clone()) != step.after {
                return Some((run_at, at));
            }
            if step.sent {
                (eta, bytes) = (String::new(), String::new());
            }
        }
    }
    None
}

fn golden_last_match_steps(run: &Value) -> Vec<LastMatchStep<'_>> {
    run["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|step| {
            let update = step.get("progressUpdate");
            let from = match update {
                Some(update) => &update["progress"],
                None => &step["held"],
            };
            LastMatchStep {
                stderr: step["pipe"] == "stderr",
                text: step["text"].as_str().unwrap_or(""),
                sent: update.is_some(),
                after: (
                    from["eta"].as_str().unwrap_or("").to_string(),
                    from["bytes"].as_str().unwrap_or("").to_string(),
                ),
            }
        })
        .collect()
}

/// The premise of `gog-progress-last-match-wins`, read from the golden alone: the TS held an ETA or a byte count
/// that is not the last one its text had read (a chunk with two reports kept the first, a pending value was not
/// replaced by a later chunk's). The TS carried pending fields from one run to the next.
fn golden_keeps_the_first_match(case: &Value) -> bool {
    let runs: Vec<Vec<LastMatchStep<'_>>> = case["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(golden_last_match_steps)
        .collect();
    first_step_off_last_match(&runs, false, true).is_some()
}

/// The last `ETA` and `Downloaded` of each whole line read, and a later chunk's match replaces a pending one; an
/// update resets both. Derived from the text and the update flags only, not from the parser's patterns.
fn expect_last_match_wins(name: &str, case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    check(golden_keeps_the_first_match(case), || {
        format!(
            "{name}: the golden never keeps a first match, so the delta names no real difference"
        )
    })?;
    let texts: Vec<Vec<LastMatchStep<'_>>> = case["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(golden_last_match_steps)
        .collect();
    let seen: Vec<Vec<LastMatchStep<'_>>> = texts
        .iter()
        .zip(trace)
        .map(|(steps, traced)| {
            steps
                .iter()
                .zip(&traced.steps)
                .map(|(step, got)| LastMatchStep {
                    stderr: step.stderr,
                    text: step.text,
                    sent: got.payload.is_some(),
                    after: match &got.payload {
                        Some(payload) => (
                            payload["progress"]["eta"]
                                .as_str()
                                .unwrap_or("")
                                .to_string(),
                            payload["progress"]["bytes"]
                                .as_str()
                                .unwrap_or("")
                                .to_string(),
                        ),
                        None => (got.pending.eta.clone(), got.pending.bytes.clone()),
                    },
                })
                .collect()
        })
        .collect();
    // A run starts with nothing pending (`begin_run`), so the rule starts over at each run.
    match first_step_off_last_match(&seen, true, false) {
        Some((run_at, at)) => Err(format!(
            "run {run_at} step {at}: holds {:?}, the last matches of the whole lines are different",
            seen[run_at][at].after
        )),
        None => Ok(()),
    }
}

/// The first step of `steps` that holds an ETA or a byte count its own run's text (up to and including the step) has not
/// printed: a figure a previous run left pending. `steps` are `(text, eta, bytes)` after each step, an update's values
/// when one went out.
fn first_carried_figure(steps: &[(&str, String, String)]) -> Option<usize> {
    let mut text = String::new();
    for (at, (piece, eta, bytes)) in steps.iter().enumerate() {
        text.push_str(piece);
        let eta_foreign = !eta.is_empty() && !text.contains(&format!("ETA: {eta}"));
        let bytes_foreign = bytes
            .strip_suffix("MB")
            .is_some_and(|figure| !text.contains(&format!("Downloaded: {figure} MiB")));
        if eta_foreign || bytes_foreign {
            return Some(at);
        }
    }
    None
}

fn golden_run_figures(run: &Value) -> Vec<(&str, String, String)> {
    golden_last_match_steps(run)
        .into_iter()
        .map(|step| (step.text, step.after.0, step.after.1))
        .collect()
}

/// The premise of `gog-progress-fresh-state-per-run`, read from the golden alone: a run after the first holds, or
/// sends, an ETA or byte count the run itself never printed.
fn golden_carries_a_figure_into_a_later_run(case: &Value) -> bool {
    case["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .skip(1)
        .any(|run| first_carried_figure(&golden_run_figures(run)).is_some())
}

/// Nothing a stopped run left pending reaches the next run: in every run of the trace, each ETA and byte count held or
/// sent was printed by that run.
fn expect_fresh_state_per_run(name: &str, case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    check(golden_carries_a_figure_into_a_later_run(case), || {
        format!("{name}: the golden never carries a figure into a later run, so the delta names no real difference")
    })?;
    for (run_at, (run, traced)) in case["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .zip(trace)
        .enumerate()
    {
        let figures: Vec<(&str, String, String)> = run["steps"]
            .as_array()
            .into_iter()
            .flatten()
            .zip(&traced.steps)
            .map(|(step, got)| {
                let (eta, bytes) = match &got.payload {
                    Some(payload) => (
                        payload["progress"]["eta"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                        payload["progress"]["bytes"]
                            .as_str()
                            .unwrap_or("")
                            .to_string(),
                    ),
                    None => (got.pending.eta.clone(), got.pending.bytes.clone()),
                };
                (step["text"].as_str().unwrap_or(""), eta, bytes)
            })
            .collect();
        if let Some(at) = first_carried_figure(&figures) {
            return Err(format!(
                "run {run_at} step {at}: holds a figure the run never printed: {:?}",
                figures[at]
            ));
        }
    }
    Ok(())
}

fn deltas_naming(name: &str) -> Vec<&'static Delta> {
    DELTAS
        .iter()
        .filter(|d| parser_deltas::names(d.key, name))
        .collect()
}

/// Every case replays against the golden, except a case a delta names: that one must differ from the golden (the
/// delta names a real difference) and satisfy what each delta naming it expects.
#[test]
fn every_case_replays_the_golden_unless_a_delta_names_it() {
    let mut unexplained = Vec::new();
    let mut hit = vec![0usize; DELTAS.len()];
    for (name, case) in &golden_cases("parsers") {
        if case["fn"] != "onInstallOrUpdateOutput" {
            continue;
        }
        let named = deltas_naming(name);
        let golden = replay(name, case);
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
        let trace = drive(name, case).unwrap_or_else(|e| panic!("{name}: {e}"));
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

/// `deltas.json` and the replay name the same deltas, each with a reason.
#[test]
fn deltas_json_names_the_replay_differences() {
    let bytes = std::fs::read(golden_dir("parsers").join("deltas.json")).expect("deltas.json");
    let file: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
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

/// A delta cannot hide a difference it does not name, nor name a case it does not explain: the cases `names` gives are
/// exactly the cases whose golden shows the premise.
#[test]
fn the_zero_delta_names_exactly_the_cases_whose_golden_shows_it() {
    let mut named = 0;
    let mut wrong = Vec::new();
    for (name, case) in &golden_cases("parsers") {
        if case["fn"] != "onInstallOrUpdateOutput" {
            continue;
        }
        let shown = golden_loses_a_zero(case);
        if parser_deltas::names("gog-progress-zero-is-a-value", name) != shown {
            wrong.push(format!("{name}: golden shows the premise: {shown}"));
        }
        named += usize::from(shown);
    }
    assert!(
        wrong.is_empty(),
        "named and shown disagree:\n{}",
        wrong.join("\n")
    );
    assert!(named > 0);
}

/// The last-match delta names exactly the cases whose golden holds a first match.
#[test]
fn the_last_match_delta_names_exactly_the_cases_whose_golden_shows_it() {
    let mut wrong = Vec::new();
    let mut named = 0;
    for (name, case) in &golden_cases("parsers") {
        if case["fn"] != "onInstallOrUpdateOutput" {
            continue;
        }
        let shown = golden_keeps_the_first_match(case);
        if parser_deltas::names("gog-progress-last-match-wins", name) != shown {
            wrong.push(format!("{name}: golden shows the premise: {shown}"));
        }
        named += usize::from(shown);
    }
    assert!(
        wrong.is_empty(),
        "named and shown disagree:\n{}",
        wrong.join("\n")
    );
    assert!(named > 0);
}

/// The fresh-state delta names exactly the cases whose golden carries a figure into a later run.
#[test]
fn the_fresh_state_delta_names_exactly_the_cases_whose_golden_shows_it() {
    let mut wrong = Vec::new();
    let mut named = 0;
    for (name, case) in &golden_cases("parsers") {
        if case["fn"] != "onInstallOrUpdateOutput" {
            continue;
        }
        let shown = golden_carries_a_figure_into_a_later_run(case);
        if parser_deltas::names("gog-progress-fresh-state-per-run", name) != shown {
            wrong.push(format!("{name}: golden shows the premise: {shown}"));
        }
        named += usize::from(shown);
    }
    assert!(
        wrong.is_empty(),
        "named and shown disagree:\n{}",
        wrong.join("\n")
    );
    assert!(named > 0);
}

// ---------------------------------------------------------------------------------------------------------
// The pattern guard
// ---------------------------------------------------------------------------------------------------------

/// The non-comment lines of `text` that hold a backslash followed by one of `d D s S w W`. The single-backslash match
/// also catches the doubled form a normal string literal needs.
fn class_shorthands_in(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .filter(|line| {
            line.match_indices('\\').any(|(i, _)| {
                matches!(
                    line[i + 1..].chars().next(),
                    Some('d' | 'D' | 's' | 'S' | 'w' | 'W')
                )
            })
        })
        .map(str::to_string)
        .collect()
}

#[test]
fn the_shorthand_scan_flags_code_and_skips_comments() {
    let text = [
        r#"let a = r"\d+";"#,
        r#"let b = "x\\s";"#,
        r"// a comment holding \d",
        r"//! a doc line holding \s",
        r#"let c = "\t\n\x{0B}";"#,
    ]
    .join("\n");
    assert_eq!(
        class_shorthands_in(&text),
        [r#"let a = r"\d+";"#, r#"let b = "x\\s";"#]
    );
}

/// The code of a source file: every line above its first `#[cfg(test)]`.
fn code_above_tests(source: &str) -> String {
    source
        .lines()
        .take_while(|line| !line.starts_with("#[cfg(test)]"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The guard on the patterns. It reads the sources of every parser and of the argv builder at run time, so it does not
/// depend on which `regex` features cargo unifies into the build and picks up a file a later plan adds.
#[test]
fn no_parser_pattern_uses_a_class_shorthand() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(src.join("parse"))
        .expect("src/parse lists")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .collect();
    files.push(src.join("command.rs"));
    files.sort();
    assert!(
        files.len() >= 4,
        "the scan reads js, progress, mod and command: {files:?}"
    );
    for file in &files {
        let source = std::fs::read_to_string(file)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()));
        let code = code_above_tests(&source);
        assert!(!source.is_empty(), "{} is empty", file.display());
        if file.ends_with("progress.rs") {
            assert!(
                code.lines().count() > 50,
                "the scan read the code above the tests"
            );
        }
        assert_eq!(
            class_shorthands_in(&code),
            Vec::<String>::new(),
            "{} has a class shorthand",
            file.display()
        );
    }
}

/// The scan is proved able to fail on a planted file of the same shape.
#[test]
fn the_scan_catches_a_planted_shorthand_above_the_tests() {
    let planted =
        "pub fn f() {}\nconst P: &str = r\"Progress: (\\d+)\";\n#[cfg(test)]\nmod tests {}\n";
    assert_eq!(
        class_shorthands_in(&code_above_tests(planted)).len(),
        1,
        "the planted line is found"
    );
    let below = "pub fn f() {}\n#[cfg(test)]\nmod tests { const P: &str = r\"\\d\"; }\n";
    assert!(class_shorthands_in(&code_above_tests(below)).is_empty());
}
