//! The Rust replay of the nile probe classifiers over `golden/classify` (92.2-05 recorded the TypeScript's vectors and
//! 92.2-13 added the five cases fed by the real 92.2-03 transcripts), and over the verdicts the flow goldens of
//! `golden/parsers` recorded.
//!
//! - `classifyNileOutput` and `classifyNileLibrarySync` cases: the recorded input is classified and the verdict must
//!   equal the recorded one;
//! - `probeNileSession` cases: the recorded chunks (a long one is written `<N x "c">`; a transcript-fed case names its
//!   transcript) go through the bounded [`OutputCapture`] and the classifier, as the probe does, so the 64000-character
//!   cap is replayed: output past it drops the tail, so a 401 after the cap classifies healthy;
//! - the constants case: every marker, status and bound equals the TypeScript's;
//! - the `parsers` cases whose entry is the probe or the library sync: their pieces (the transcript cut by its mode,
//!   CRLF on the win32 twins) are captured and classified, and the verdict must equal the recorded
//!   `probeNileSession` return or `probeOutcomes.nile`.
//!
//! Two findings are pinned by the goldens and copied: the real `auth-expired` transcript (`ValueError: Padding is
//! incorrect.`, exit 1) classifies as `unknown`, not `expired`, because it carries no refresh-failure line; and a sync
//! that logs an `ERROR` line and exits 0 has no success marker, so its verdict is `unknown`.

use gamelib_nile::parse::classify::{
    classify_nile_library_sync, classify_nile_output, ClassifierInput, OutputCapture,
    NILE_AUTH_FAILURE_STATUSES, NILE_LIBRARY_SYNC_SUCCESS_MARKER, NILE_NO_GAMES_INSTALLED_MARKER,
    NILE_PROBE_ABORT_ID, NILE_REFRESH_FAILURE_MARKER, SIGN_IN_PROBE_OUTPUT_CAP,
};
use gamelib_nile::testing::{
    assert_floor, golden_cases, golden_dir, load_transcript_named, manifest_of, parsers_case_pieces,
};
use gamelib_signin::SignInProbeOutcome;
use serde_json::Value;

fn outcome_name(outcome: SignInProbeOutcome) -> &'static str {
    match outcome {
        SignInProbeOutcome::Healthy => "healthy",
        SignInProbeOutcome::Expired => "expired",
        SignInProbeOutcome::Unknown => "unknown",
    }
}

fn input_of<'a>(name: &str, case: &'a Value) -> Result<ClassifierInput<'a>, String> {
    let input = &case["input"];
    let flag = |key: &str| {
        input[key]
            .as_bool()
            .ok_or_else(|| format!("{name}: input.{key} is not a boolean"))
    };
    Ok(ClassifierInput {
        output: input["output"]
            .as_str()
            .ok_or_else(|| format!("{name}: input.output is not text"))?,
        observed: flag("observed")?,
        errored: flag("errored")?,
        aborted: flag("aborted")?,
    })
}

/// `<128000 x "x">`: a long recorded chunk written by its length and character.
fn expand(chunk: &str) -> String {
    let Some(rest) = chunk.strip_prefix('<') else {
        return chunk.to_string();
    };
    let Some((count, tail)) = rest.split_once(" x \"") else {
        return chunk.to_string();
    };
    let (Ok(count), Some(c)) = (count.parse::<usize>(), tail.strip_suffix("\">")) else {
        return chunk.to_string();
    };
    c.repeat(count)
}

/// One `classify` case: replay and compare. `Ok` names the function replayed.
fn replay(name: &str, case: &Value) -> Result<&'static str, String> {
    let recorded = case["result"]
        .as_str()
        .ok_or_else(|| format!("{name}: no recorded verdict"));
    match case["fn"].as_str().unwrap_or("") {
        "classifyNileOutput" => {
            let verdict = classify_nile_output(input_of(name, case)?);
            check(name, verdict, recorded?)?;
            Ok("output")
        }
        "classifyNileLibrarySync" => {
            let verdict = classify_nile_library_sync(input_of(name, case)?);
            if verdict == SignInProbeOutcome::Expired {
                return Err(format!(
                    "{name}: the library-sync observer answered expired"
                ));
            }
            check(name, verdict, recorded?)?;
            Ok("sync")
        }
        "probeNileSession" => {
            let chunks: Vec<String> = if let Some(id) = case["transcript"].as_str() {
                load_transcript_named(id)
                    .chunks
                    .into_iter()
                    .map(|c| c.text)
                    .collect()
            } else {
                case["chunks"]
                    .as_array()
                    .ok_or_else(|| format!("{name}: no chunks"))?
                    .iter()
                    .map(|c| expand(c.as_str().unwrap_or("")))
                    .collect()
            };
            let lengths: Vec<usize> = case["chunkLengths"]
                .as_array()
                .ok_or_else(|| format!("{name}: no chunkLengths"))?
                .iter()
                .map(|n| n.as_u64().unwrap_or(0) as usize)
                .collect();
            let actual: Vec<usize> = chunks.iter().map(|c| c.encode_utf16().count()).collect();
            if actual != lengths {
                return Err(format!(
                    "{name}: chunk lengths {actual:?}, recorded {lengths:?}"
                ));
            }
            if case["abortId"] != NILE_PROBE_ABORT_ID {
                return Err(format!("{name}: abort id {}", case["abortId"]));
            }
            let verdict = match &case["runnerResult"] {
                // The runner call rejects: the probe's `catch` answers unknown.
                Value::String(s) if s == "rejects" => SignInProbeOutcome::Unknown,
                result => {
                    let mut capture = OutputCapture::new();
                    for chunk in &chunks {
                        capture.on_output(chunk);
                    }
                    classify_nile_output(ClassifierInput {
                        output: capture.text(),
                        observed: capture.observed(),
                        errored: result["error"].as_str().is_some_and(|e| !e.is_empty()),
                        aborted: result["abort"].as_bool().unwrap_or(false),
                    })
                }
            };
            check(name, verdict, recorded?)?;
            Ok("probe")
        }
        "constants" => {
            let statuses: Vec<&str> = case["authFailureStatuses"]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let same = case["refreshFailureMarker"] == NILE_REFRESH_FAILURE_MARKER
                && statuses == NILE_AUTH_FAILURE_STATUSES
                && case["noGamesInstalledMarker"] == NILE_NO_GAMES_INSTALLED_MARKER
                && case["librarySyncSuccessMarker"] == NILE_LIBRARY_SYNC_SUCCESS_MARKER
                && case["outputCapChars"] == SIGN_IN_PROBE_OUTPUT_CAP
                && case["probeAbortId"] == NILE_PROBE_ABORT_ID;
            if same {
                Ok("constants")
            } else {
                Err(format!(
                    "{name}: a marker, status or bound differs from the TypeScript's"
                ))
            }
        }
        other => Err(format!("{name}: unknown function `{other}`")),
    }
}

fn check(name: &str, verdict: SignInProbeOutcome, recorded: &str) -> Result<(), String> {
    if outcome_name(verdict) == recorded {
        Ok(())
    } else {
        Err(format!(
            "{name}: verdict {}, recorded {recorded}",
            outcome_name(verdict)
        ))
    }
}

#[test]
fn every_golden_classify_case_gets_the_verdict_the_typescript_gave() {
    let cases = golden_cases("classify");
    let (count, floor) = manifest_of(&golden_dir("classify"));
    assert_eq!(cases.len(), count, "MANIFEST count is not the case count");
    let mut tally = std::collections::BTreeMap::<&str, usize>::new();
    for (name, case) in &cases {
        *tally
            .entry(replay(name, case).unwrap_or_else(|e| panic!("{e}")))
            .or_default() += 1;
    }
    let of = |family: &str| tally.get(family).copied().unwrap_or(0);
    // 29 + 3 output vectors... measured: output 29, sync 13, probe 16, constants 1.
    assert_floor("classify output", of("output"), 29);
    assert_floor("classify library-sync", of("sync"), 13);
    assert_floor("classify probe", of("probe"), 16);
    assert_floor("classify constants", of("constants"), 1);
    assert_floor(
        "classify total",
        of("output") + of("sync") + of("probe") + of("constants"),
        floor,
    );
}

#[test]
fn the_five_transcript_fed_cases_are_in_the_family() {
    let cases = golden_cases("classify");
    for id in [
        "probe-transcript-list-updates",
        "probe-transcript-list-updates-none-installed",
        "probe-transcript-auth-expired",
        "librarysync-transcript-library-sync",
        "librarysync-transcript-library-sync-network-down",
    ] {
        let case = cases
            .iter()
            .find(|(n, _)| n == id)
            .unwrap_or_else(|| panic!("no golden {id}"));
        assert_eq!(case.1["inputSource"], "real-transcript", "{id}");
    }
    // The real auth-expired transcript carries no refresh-failure line: a Padding error is `unknown`, not `expired`.
    let (name, case) = cases
        .iter()
        .find(|(n, _)| n == "probe-transcript-auth-expired")
        .expect("auth-expired");
    assert_eq!(case["result"], "unknown", "{name}");
}

#[test]
fn the_capture_cap_is_replayed_output_past_it_drops_the_tail() {
    let cases = golden_cases("classify");
    let (name, case) = cases
        .iter()
        .find(|(n, _)| n == "probe-output-over-the-capture-cap-drops-the-tail")
        .expect("the cap case");
    // A 401 line after 64000 filler characters is dropped, so the run classifies healthy.
    assert_eq!(case["result"], "healthy");
    assert_eq!(replay(name, case), Ok("probe"));
    // And the line itself, inside the cap, is expired.
    let (name, case) = cases
        .iter()
        .find(|(n, _)| n == "probe-a-401-line-inside-the-cap-then-filler")
        .expect("the inside-the-cap case");
    assert_eq!(case["result"], "expired");
    assert_eq!(replay(name, case), Ok("probe"));
}

#[test]
fn a_classify_case_with_another_verdict_input_or_constant_is_refused() {
    let cases = golden_cases("classify");
    let pick = |id: &str| {
        cases
            .iter()
            .find(|(n, _)| n == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    let (name, case) = pick("output-status-401");
    let mut broken = case.clone();
    broken["result"] = Value::from("healthy");
    assert!(replay(name, &broken).unwrap_err().contains("verdict"));
    let mut broken = case.clone();
    broken["input"]["output"] = Value::from("Failed to refresh the token <Response [503]>");
    assert!(replay(name, &broken).unwrap_err().contains("verdict"));

    let (name, case) = pick("probe-401-refresh-failure");
    let mut broken = case.clone();
    broken["chunkLengths"] = Value::from(vec![1]);
    assert!(replay(name, &broken).unwrap_err().contains("chunk lengths"));

    let (name, case) = pick("constants-markers-and-statuses");
    let mut broken = case.clone();
    broken["outputCapChars"] = Value::from(63_999);
    assert!(replay(name, &broken).unwrap_err().contains("differs"));
}

// ---------------------------------------------------------------------------------------------------------------
// the verdicts the flow goldens of golden/parsers recorded

#[test]
fn the_probe_and_sync_verdicts_of_the_parsers_goldens_are_the_classifiers_answer() {
    let cases = golden_cases("parsers");
    let (mut probes, mut syncs) = (0, 0);
    for (name, case) in &cases {
        let entry = case["entry"].as_str().unwrap_or("");
        let is_probe = entry.ends_with("probeNileSession");
        let is_sync = entry == "NileLibraryManager.refresh";
        if !is_probe && !is_sync {
            continue;
        }
        let pieces = parsers_case_pieces(name, case).unwrap_or_else(|e| panic!("{e}"));
        let transcript = load_transcript_named(
            case["input"]["transcript"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: no transcript")),
        );
        let mut capture = OutputCapture::new();
        for piece in &pieces {
            capture.on_output(&piece.text);
        }
        let input = ClassifierInput {
            output: capture.text(),
            observed: capture.observed(),
            errored: transcript.errored(),
            aborted: false,
        };
        if is_probe {
            let verdict = classify_nile_output(input);
            let recorded = case["result"]["returned"]["probeNileSession"]["returned"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: no recorded probe verdict"));
            check(name, verdict, recorded).unwrap_or_else(|e| panic!("{e}"));
            probes += 1;
        } else {
            let verdict = classify_nile_library_sync(input);
            let recorded = case["state"]["probeOutcomes"]["nile"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: no recorded sync verdict"));
            check(name, verdict, recorded).unwrap_or_else(|e| panic!("{e}"));
            syncs += 1;
        }
    }
    assert_floor("parsers probe verdicts", probes, 36);
    assert_floor("parsers sync verdicts", syncs, 24);
}
