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
            let outcome = state.on_chunk(action, text, &mut baselines, &app);
            steps.push(StepTrace {
                parsed,
                payload: outcome.payload(&app),
                log: outcome.log_line(&title_of(&app)),
                pending: state.pending().clone(),
            });
        }
        runs.push(RunTrace { app, steps });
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

/// Compares a trace to what the TS recorded; `Ok` carries the number of steps compared.
pub fn compare(case: &Value, trace: &[RunTrace]) -> Result<usize, String> {
    let mut steps_compared = 0;
    for (run_at, (run, traced)) in case["runs"]
        .as_array()
        .ok_or("case has no runs")?
        .iter()
        .zip(trace)
        .enumerate()
    {
        let steps = run["steps"].as_array().ok_or("run has no steps")?;
        check(steps.len() == traced.steps.len(), || {
            format!(
                "run {run_at}: {} steps traced of {}",
                traced.steps.len(),
                steps.len()
            )
        })?;
        for (step_at, (step, got)) in steps.iter().zip(&traced.steps).enumerate() {
            let at = format!("run {run_at} step {step_at}");
            compare_parsed(got.parsed, &step["parsed"]).map_err(|e| format!("{at}: {e}"))?;
            match &got.payload {
                None => {
                    check(
                        step.get("progressUpdate").is_none()
                            && step.get("bus").is_none()
                            && step.get("log").is_none(),
                        || format!("{at}: nothing to send, but the golden sent an update"),
                    )?;
                }
                Some(payload) => {
                    let want = wire_payload(step.get("progressUpdate").ok_or_else(|| {
                        format!("{at}: an update was built, the golden has none")
                    })?)?;
                    check(*payload == want, || {
                        format!("{at}: payload {payload}, want {want}")
                    })?;
                    let bus = step
                        .get("bus")
                        .ok_or_else(|| format!("{at}: the golden has no bus emit"))?;
                    check(
                        bus["event"] == json!(format!("progressUpdate-{}", traced.app)),
                        || format!("{at}: bus event {}", bus["event"]),
                    )?;
                    check(wire_payload(&bus["payload"])? == want, || {
                        format!("{at}: bus payload")
                    })?;
                    let log = got.log.as_deref().ok_or("an update has a log line")?;
                    check(step["log"].as_str() == Some(log), || {
                        format!("{at}: log {log:?}, want {}", step["log"])
                    })?;
                }
            }
            compare_pending(&got.pending, &step["held"]).map_err(|e| format!("{at}: {e}"))?;
            steps_compared += 1;
        }
    }
    Ok(steps_compared)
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

/// The tracer (D-13): the real install transcript, through the Rust progress parser, equals the TS golden: every
/// strict read, every held field, and the same updates, log lines and bus emits at the same chunks.
#[test]
fn tracer_real_download_matches_the_ts_golden() {
    let case = case_named(TRACER);
    assert_eq!(case["runs"][0]["source"], "real");
    let compared = replay(TRACER, &case).unwrap_or_else(|e| panic!("{TRACER}: {e}"));
    assert!(compared > 20, "the case carries real steps: {compared}");
    let updates = drive(TRACER, &case)
        .expect("the tracer drives")
        .iter()
        .flat_map(|run| &run.steps)
        .filter(|step| step.payload.is_some())
        .count();
    let golden_updates = case["runs"][0]["steps"]
        .as_array()
        .expect("steps")
        .iter()
        .filter(|step| step.get("progressUpdate").is_some())
        .count();
    assert!(updates > 0, "the tracer compared an update");
    assert_eq!(updates, golden_updates);
    println!("tracer compared {compared} steps, {updates} updates");
}

/// 82 D-05: each comparison is proved able to fail, by planting one mismatch in a copy of a case.
#[test]
fn a_planted_mismatch_in_a_copy_of_the_tracer_fails_the_replay() {
    let case = case_named(TRACER);
    replay(TRACER, &case).expect("the unedited case replays");
    let emitting = case["runs"][0]["steps"]
        .as_array()
        .and_then(|steps| steps.iter().position(|s| s.get("progressUpdate").is_some()))
        .expect("the case emits");
    let plant = |edit: &dyn Fn(&mut Value)| {
        let mut copy = case.clone();
        edit(&mut copy["runs"][0]["steps"][emitting]);
        replay(TRACER, &copy)
    };
    assert!(
        plant(&|s| s["progressUpdate"]["progress"]["percent"] = json!(99.99)).is_err(),
        "percent"
    );
    assert!(
        plant(&|s| s["progressUpdate"]["progress"]["eta"] = json!("99:99:99")).is_err(),
        "eta"
    );
    assert!(
        plant(&|s| s["bus"]["event"] = json!("progressUpdate-other")).is_err(),
        "bus event"
    );
    assert!(
        plant(&|s| s["log"] = json!("Progress for nobody")).is_err(),
        "log text"
    );
    assert!(
        plant(&|s| s["held"]["bytes"] = json!("1.00MB")).is_err(),
        "held bytes"
    );
    assert!(
        plant(&|s| s["parsed"] = json!(null)).is_err(),
        "the strict read"
    );
    assert!(
        plant(&|s| {
            s.as_object_mut().map(|o| o.remove("progressUpdate"));
        })
        .is_err(),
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
    let mut edited = pick("boundary--zero-percent-refill");
    edited["runs"][0]["steps"][0]["held"]["eta"] = json!("00:00:08");
    write("boundary--zero-percent-refill", &edited);
    let err = replay_all(&golden_cases_in(dir.path())).unwrap_err();
    assert!(err.contains("boundary--zero-percent-refill"), "{err}");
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
