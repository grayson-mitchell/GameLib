//! SC3 over every real transcript (Phase 91, D-13): each committed transcript case (91-03 and 91-04 captured
//! the real legendary 0.21.0, plus the synthetic cases for the shapes no real run produced) goes through the
//! Rust parsers IN PROCESS at the recorded boundaries, never through a pipe (a pipe may coalesce chunks, and the
//! progress parser answers by chunk). For every case:
//!
//! - `legendaryVersion` and `source` are carried, and the `parserMatchCounts` in `meta.json` equal what the Rust
//!   patterns and substring checks count over each pipe's joined text (the 22 keys, exactly);
//! - the progress parser runs at the four fragmentations (`recorded`, `line`, `whole`, `split-mid-line`) and with
//!   CRLF. Where `golden/progress` has the variant (the six transcripts that reach the parser), the pieces the
//!   Rust `fragment` makes are the pieces the TypeScript harness cut, and the emitted payload sequence is the one
//!   the TS emitted. Everywhere, CRLF never changes what is emitted. `whole` and `split-mid-line` DO emit
//!   differently from `recorded` (one update, and none, for the real install), which is the Pitfall 1 evidence
//!   that the unit is the chunk, not the line;
//! - both classifiers run over the capture at every variant and answer the same each time (a verdict is a
//!   property of the text, not of where the pipe cut it), and equal the `golden/classify` answer where there is
//!   one (7 status and 9 launch-failure cases);
//! - the one-shot checks run over stderr: the import error lines (the same under CRLF), the memory-error retry
//!   trigger, the egl-sync failure test and the failed sign-in line, each agreeing with the counts.
//!
//! The case count floor below equals the committed transcript `MANIFEST.json`, so editing the JSON alone cannot
//! lower the bar, and the checks are proved able to fail by editing a copy of a case (the vacuous-pass guard).

use std::collections::BTreeMap;

use gamelib_legendary::parse::classify::{
    classify_launch_failure, classify_status, LaunchInput, OutputCapture, StatusInput,
    LEGENDARY_LAUNCH_OUTPUT_CAP, SIGN_IN_PROBE_OUTPUT_CAP,
};
use gamelib_legendary::parse::output::{
    auth_login_failed, egl_sync_failed, import_error_lines, import_error_text, is_memory_error,
};
use gamelib_legendary::parse::progress::{match_counts, Action, ProgressState};
use gamelib_legendary::testing::{
    fixtures_root, fragment, golden_cases, list_transcript_ids, load_transcript_named, manifest_of,
    Chunk, Fragmentation, Pipe, Transcript,
};
use serde_json::{json, Value};

mod progress_deltas;

/// The count of transcript cases this file replays; the committed `MANIFEST.json` must equal it.
const TRANSCRIPT_FLOOR: usize = 44;
/// How many transcripts have a `golden/classify` status answer and a launch-failure answer.
const STATUS_GOLDENS: usize = 7;
const LAUNCH_GOLDENS: usize = 9;
/// The transcripts `golden/progress` replays (it records seven variants of each).
const PROGRESS_TRANSCRIPTS: [&str; 6] = [
    "install-capture-title",
    "install-aborted",
    "install-memory-error",
    "repair-capture-title",
    "update-capture-title",
    "update-progress-synthetic",
];

fn count_literal(text: &str, literal: &str) -> usize {
    text.matches(literal).count()
}

/// The `parserMatchCounts` of one pipe's text, keyed as `meta.json` keys them (without the pipe prefix).
fn counts_of(text: &str) -> BTreeMap<String, usize> {
    let mut counts: BTreeMap<String, usize> = match_counts(text)
        .into_iter()
        .map(|(name, n)| (name.to_string(), n))
        .collect();
    counts.insert(
        "overlayEnabled".into(),
        count_literal(text, "Overlay enabled"),
    );
    counts.insert("errorLine".into(), import_error_lines(text).len());
    counts.insert("memoryError".into(), count_literal(text, "MemoryError:"));
    counts.insert(
        "authFailure".into(),
        count_literal(
            text,
            gamelib_legendary::parse::classify::EPIC_AUTH_FAILURE_MARKER,
        ),
    );
    counts.insert(
        "networkFailure".into(),
        count_literal(
            text,
            gamelib_legendary::parse::classify::EPIC_NETWORK_FAILURE_MARKER,
        ),
    );
    counts.insert(
        "loginFailed".into(),
        count_literal(
            text,
            gamelib_legendary::parse::classify::LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER,
        ),
    );
    counts
}

fn check_meta(transcript: &Transcript) -> Result<(), String> {
    let meta = &transcript.meta;
    let id = &transcript.case_id;
    if !meta["legendaryVersion"]
        .as_str()
        .is_some_and(|v| !v.is_empty())
    {
        return Err(format!("{id}: no legendaryVersion"));
    }
    if !matches!(meta["source"].as_str(), Some("real" | "synthetic")) {
        return Err(format!("{id}: source is {}", meta["source"]));
    }
    let recorded = meta["parserMatchCounts"]
        .as_object()
        .ok_or_else(|| format!("{id}: no parserMatchCounts"))?;
    let mut want: BTreeMap<String, usize> = BTreeMap::new();
    for (key, value) in recorded {
        want.insert(
            key.clone(),
            value.as_u64().ok_or("a count is not a number")? as usize,
        );
    }
    let mut have: BTreeMap<String, usize> = BTreeMap::new();
    for (prefix, pipe) in [("stdout", Pipe::Stdout), ("stderr", Pipe::Stderr)] {
        for (name, n) in counts_of(&transcript.pipe_text(pipe)) {
            have.insert(format!("{prefix}.{name}"), n);
        }
    }
    if have != want {
        let differing: Vec<String> = have
            .iter()
            .filter(|(k, v)| want.get(*k) != Some(v))
            .map(|(k, v)| format!("{k}: rust {v}, recorded {:?}", want.get(k)))
            .collect();
        return Err(format!("{id}: parserMatchCounts differ: {differing:?}"));
    }
    Ok(())
}

/// The payloads a progress run emits, in order, for the pieces handed to the parser.
fn progress_run(pieces: &[Chunk], action: Action, total: f64, app: &str) -> Vec<Value> {
    let mut state = ProgressState::new();
    pieces
        .iter()
        .filter_map(|piece| state.on_chunk(action, &piece.text, total).payload(app))
        .collect()
}

/// The three number fields as `JSON.stringify` writes them, so a golden that names `Infinity` compares.
fn wire(payload: &Value) -> Value {
    let mut payload = payload.clone();
    if let Some(progress) = payload.get_mut("progress").and_then(Value::as_object_mut) {
        for key in ["percent", "diskSpeed", "downSpeed"] {
            let number = match progress.get(key) {
                Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
                Some(Value::String(s)) => match s.as_str() {
                    "Infinity" => f64::INFINITY,
                    "-Infinity" => f64::NEG_INFINITY,
                    _ => f64::NAN,
                },
                _ => f64::NAN,
            };
            progress.insert(
                key.to_string(),
                gamelib_legendary::parse::js::json_number(number),
            );
        }
    }
    payload
}

/// The manifest `download_size` a run with no golden would have been given: the transcript's own `Download size:`
/// line in bytes, or the capture title's when it prints none (the total the real install used).
fn manifest_bytes_from(text: &str) -> f64 {
    text.split("Download size: ")
        .nth(1)
        .and_then(|rest| rest.split(" MiB").next())
        .and_then(|mib| mib.parse::<f64>().ok())
        .map_or(145_327_437.0, |mib| mib * 1024.0 * 1024.0)
}

fn variant_name(mode: Fragmentation, crlf: bool) -> Option<&'static str> {
    match (mode, crlf) {
        (Fragmentation::Recorded, false) => Some("recorded"),
        (Fragmentation::Line, false) => Some("line"),
        (Fragmentation::Whole, false) => Some("whole"),
        (Fragmentation::SplitMidLine, false) => Some("split-mid-line"),
        (Fragmentation::Recorded, true) => Some("recorded-crlf"),
        _ => None,
    }
}

/// Everything compared for one transcript; `Ok` carries nothing, `Err` names the first difference.
fn check_transcript(
    transcript: &Transcript,
    progress_goldens: &BTreeMap<String, Value>,
    classify_goldens: &BTreeMap<String, Value>,
    tally: &mut Tally,
) -> Result<(), String> {
    let id = transcript.case_id.as_str();
    check_meta(transcript)?;

    // The progress parser at every fragmentation, LF and CRLF.
    let from_golden = |variant: &str| progress_goldens.get(&format!("progress--{id}--{variant}"));
    let (action, total, app) = match from_golden("recorded") {
        Some(golden) => {
            let run = &golden["runs"][0];
            (
                Action::parse(run["action"].as_str().unwrap_or("")).ok_or("golden action")?,
                run["totalDownloadSize"].as_f64().unwrap_or(f64::NAN),
                golden["app"].as_str().unwrap_or("app").to_string(),
            )
        }
        None => (
            Action::Installing,
            manifest_bytes_from(&transcript.text()),
            "app".to_string(),
        ),
    };
    let mut emitted: BTreeMap<(Fragmentation, bool), Vec<Value>> = BTreeMap::new();
    for mode in Fragmentation::ALL {
        for crlf in [false, true] {
            let pieces = fragment(&transcript.chunks, mode, crlf);
            let payloads: Vec<Value> = progress_run(&pieces, action, total, &app)
                .iter()
                .map(wire)
                .collect();
            if let Some(golden) = variant_name(mode, crlf).and_then(from_golden) {
                // The pieces the TS harness cut are the pieces this `fragment` cuts.
                let want_pieces: Vec<&str> = golden["runs"][0]["steps"]
                    .as_array()
                    .ok_or("golden steps")?
                    .iter()
                    .map(|s| s["text"].as_str().unwrap_or(""))
                    .collect();
                let have_pieces: Vec<&str> = pieces.iter().map(|p| p.text.as_str()).collect();
                if have_pieces != want_pieces {
                    return Err(format!(
                        "{id} {mode:?} crlf={crlf}: the pieces differ from the TS cut"
                    ));
                }
                let want: Vec<Value> = golden["runs"][0]["steps"]
                    .as_array()
                    .ok_or("golden steps")?
                    .iter()
                    .filter_map(|s| s["frontend"].get(0).map(|f| wire(&f["payload"])))
                    .collect();
                // A case a `golden/progress/deltas.json` key names answers differently from the TS by design; the
                // `golden_progress` replay holds it to that delta's own expectation, and the pieces above still match.
                let named_by_a_delta = variant_name(mode, crlf).is_some_and(|variant| {
                    progress_deltas::any_names(&format!("progress--{id}--{variant}"))
                });
                if !named_by_a_delta && payloads != want {
                    return Err(format!(
                        "{id} {mode:?} crlf={crlf}: emitted {} updates, the TS emitted {}",
                        payloads.len(),
                        want.len()
                    ));
                }
                tally.progress_variants += 1;
            }
            emitted.insert((mode, crlf), payloads);
        }
    }
    for mode in Fragmentation::ALL {
        if emitted[&(mode, false)] != emitted[&(mode, true)] {
            return Err(format!(
                "{id} {mode:?}: CRLF changed what the progress parser emitted"
            ));
        }
    }
    let progress_counts = [
        "downloadSize",
        "eta",
        "downloaded",
        "downSpeed",
        "diskSpeed",
    ]
    .map(|name| {
        transcript.meta["parserMatchCounts"][format!("stderr.{name}")]
            .as_u64()
            .unwrap_or(0)
    });
    let reaches_parser = progress_counts.iter().all(|n| *n >= 1);
    if reaches_parser
        && id != "install-aborted"
        && emitted[&(Fragmentation::Recorded, false)].is_empty()
    {
        return Err(format!(
            "{id}: all five progress lines are present but nothing was emitted"
        ));
    }
    if PROGRESS_TRANSCRIPTS.contains(&id) {
        tally.progress_transcripts += 1;
    }

    // The classifiers at every variant: one verdict, and the golden's where it has one.
    let errored = transcript.errored();
    let mut status_answers = Vec::new();
    let mut launch_answers = Vec::new();
    for mode in Fragmentation::ALL {
        for crlf in [false, true] {
            let pieces = fragment(&transcript.chunks, mode, crlf);
            let mut status_capture = OutputCapture::new(SIGN_IN_PROBE_OUTPUT_CAP);
            let mut launch_capture = OutputCapture::new(LEGENDARY_LAUNCH_OUTPUT_CAP);
            for piece in &pieces {
                status_capture.on_output(&piece.text);
                launch_capture.on_output(&piece.text);
            }
            status_answers.push(
                classify_status(&StatusInput {
                    output: status_capture.text(),
                    observed: status_capture.observed(),
                    errored,
                    aborted: false,
                })
                .as_str(),
            );
            launch_answers.push(
                classify_launch_failure(&LaunchInput {
                    output: launch_capture.text(),
                    errored,
                    aborted: false,
                })
                .map(|k| k.as_str()),
            );
        }
    }
    if status_answers.iter().any(|a| *a != status_answers[0]) {
        return Err(format!(
            "{id}: the status verdict depends on the fragmentation: {status_answers:?}"
        ));
    }
    if launch_answers.iter().any(|a| *a != launch_answers[0]) {
        return Err(format!(
            "{id}: the launch failure depends on the fragmentation: {launch_answers:?}"
        ));
    }
    if let Some(golden) = classify_goldens.get(&format!("classify--status-{id}")) {
        if golden["output"] != status_answers[0] {
            return Err(format!(
                "{id}: status {:?}, golden {}",
                status_answers[0], golden["output"]
            ));
        }
        tally.status_goldens += 1;
    }
    if let Some(golden) = classify_goldens.get(&format!("classify--launch-{id}")) {
        if golden["output"] != json!(launch_answers[0]) {
            return Err(format!(
                "{id}: launch {:?}, golden {}",
                launch_answers[0], golden["output"]
            ));
        }
        tally.launch_goldens += 1;
    }

    // The one-shot checks over stderr, each against the recorded counts.
    let stderr = transcript.pipe_text(Pipe::Stderr);
    let recorded = |name: &str| {
        transcript.meta["parserMatchCounts"][format!("stderr.{name}")]
            .as_u64()
            .unwrap_or(0)
    };
    if is_memory_error(&stderr) != (recorded("memoryError") > 0) {
        return Err(format!(
            "{id}: the memory-error check disagrees with the count"
        ));
    }
    if auth_login_failed(&stderr) {
        return Err(format!(
            "{id}: no capture prints the failed sign-in line, the check fired"
        ));
    }
    if import_error_lines(&stderr).len() as u64 != recorded("errorLine") {
        return Err(format!(
            "{id}: the import error lines disagree with the count"
        ));
    }
    let crlf_stderr: String = fragment(&transcript.chunks, Fragmentation::Whole, true)
        .into_iter()
        .filter(|c| c.pipe == Pipe::Stderr)
        .map(|c| c.text)
        .collect();
    if import_error_text(&crlf_stderr) != import_error_text(&stderr) {
        return Err(format!("{id}: CRLF changed the import error text"));
    }
    if id == "egl-sync-error" && !egl_sync_failed(&stderr) {
        return Err(format!(
            "{id}: the egl-sync failure test did not fire on its own capture"
        ));
    }
    if id == "import-missing-folder" && import_error_text(&stderr).is_empty() {
        return Err(format!("{id}: the import error text is empty"));
    }
    if id == "install-memory-error" && !is_memory_error(&stderr) {
        return Err(format!(
            "{id}: the memory-error check did not fire on its own capture"
        ));
    }
    Ok(())
}

#[derive(Default)]
struct Tally {
    progress_variants: usize,
    progress_transcripts: usize,
    status_goldens: usize,
    launch_goldens: usize,
}

fn goldens(slice: &str) -> BTreeMap<String, Value> {
    golden_cases(slice).into_iter().collect()
}

#[test]
fn every_transcript_passes_every_parser_at_every_fragmentation() {
    let ids = list_transcript_ids();
    let (count, floor) = manifest_of(&fixtures_root().join("transcripts"));
    assert_eq!(
        ids.len(),
        count,
        "the cases on disk equal the manifest count"
    );
    assert_eq!(
        count, TRANSCRIPT_FLOOR,
        "the manifest count equals the floor this file carries"
    );
    assert!(
        floor <= count && floor > 0,
        "the manifest floor is positive and within the count"
    );

    let progress = goldens("progress");
    let classify = goldens("classify");
    let mut tally = Tally::default();
    let mut real = 0;
    for id in &ids {
        let transcript = load_transcript_named(id);
        check_transcript(&transcript, &progress, &classify, &mut tally)
            .unwrap_or_else(|e| panic!("{e}"));
        real += usize::from(transcript.meta["source"] == "real");
    }
    assert!(
        real * 2 > ids.len(),
        "most of the cases are real captures: {real} of {}",
        ids.len()
    );
    assert_eq!(
        tally.progress_transcripts,
        PROGRESS_TRANSCRIPTS.len(),
        "every progress transcript was replayed"
    );
    assert_eq!(
        tally.progress_variants,
        PROGRESS_TRANSCRIPTS.len() * 5,
        "five recorded variants each"
    );
    assert_eq!(
        tally.status_goldens, STATUS_GOLDENS,
        "every status golden was compared"
    );
    assert_eq!(
        tally.launch_goldens, LAUNCH_GOLDENS,
        "every launch-failure golden was compared"
    );
    println!("transcripts: replayed {} cases ({real} real)", ids.len());
}

#[test]
fn the_real_install_transcript_emits_differently_at_different_fragmentations() {
    // Pitfall 1: the same output cut differently emits at different chunks.
    let transcript = load_transcript_named("install-capture-title");
    let count = |mode| {
        progress_run(
            &fragment(&transcript.chunks, mode, false),
            Action::Installing,
            145_327_437.0,
            "app",
        )
        .len()
    };
    assert_eq!(count(Fragmentation::Recorded), 8);
    assert_eq!(count(Fragmentation::Line), 8);
    assert_eq!(count(Fragmentation::Whole), 1);
    assert_eq!(count(Fragmentation::SplitMidLine), 0);
}

/// 82 D-05: each check is proved able to fail, by planting one mismatch in a copy of a case.
#[test]
fn a_planted_mismatch_in_a_copy_of_a_case_fails_the_checks() {
    let progress = goldens("progress");
    let classify = goldens("classify");
    let run = |t: &Transcript| check_transcript(t, &progress, &classify, &mut Tally::default());

    let original = load_transcript_named("install-capture-title");
    run(&original).expect("the unedited case passes");

    // A recorded count that no longer matches the text.
    let mut edited = original.clone();
    edited.meta["parserMatchCounts"]["stderr.eta"] = json!(9);
    assert!(run(&edited).is_err(), "a changed count");

    // A missing label.
    let mut edited = original.clone();
    edited.meta["legendaryVersion"] = json!("");
    assert!(run(&edited).is_err(), "no legendaryVersion");
    let mut edited = original.clone();
    edited.meta["source"] = json!("guessed");
    assert!(run(&edited).is_err(), "an unknown source");

    // A chunk edited so the progress parser answers differently from the TS golden (and the counts move).
    let mut edited = original.clone();
    let at = edited
        .chunks
        .iter()
        .position(|c| c.text.contains("ETA: "))
        .expect("the transcript has an ETA line");
    edited.chunks[at].text = edited.chunks[at].text.replace("ETA: ", "ETB: ");
    assert!(
        run(&edited).is_err(),
        "an edited chunk the counts no longer match"
    );
    // With the recorded count brought in line, the pieces and updates still differ from the TS golden.
    let eta = edited.meta["parserMatchCounts"]["stderr.eta"]
        .as_u64()
        .expect("count")
        - 1;
    edited.meta["parserMatchCounts"]["stderr.eta"] = json!(eta);
    let error = run(&edited).expect_err("an edited chunk the golden no longer matches");
    assert!(
        error.contains("TS"),
        "the golden comparison caught it: {error}"
    );

    // A classifier answer that moves with the text.
    let expired = load_transcript_named("status-json-expired-token");
    run(&expired).expect("the unedited expired case passes");
    let mut edited = expired.clone();
    for chunk in &mut edited.chunks {
        chunk.text = chunk.text.replace(
            "Stored credentials are no longer valid",
            "Stored credentials are fine",
        );
    }
    assert!(
        run(&edited).is_err(),
        "a text with its marker removed, counts unchanged"
    );
    edited.meta["parserMatchCounts"]["stderr.authFailure"] = json!(0);
    let error = run(&edited).expect_err("a text with its marker removed");
    assert!(
        error.contains("golden"),
        "the classify golden caught it: {error}"
    );
}
