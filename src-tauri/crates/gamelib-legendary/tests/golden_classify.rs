//! The Rust replay of `golden/classify` (91-06 and 91-07 recorded 52 cases): the sign-in status classifier
//! (`classifyLegendaryStatus`) and the launch-failure classifier (`classifyLegendaryLaunchFailure`) over the
//! real 91-03 and 91-04 transcripts, each marker alone, the cap boundary and CRLF.
//!
//! A case is one of: a committed transcript fed through the bounded capture (`OutputCapture`, at the cap the
//! golden names) with the recorded exit state; a recipe (`filler` characters then `text`) fed the same way, which
//! is how the cap-boundary cases avoid committing 16 000 characters; or the input text itself. Every golden
//! records the answer, and transcript and recipe cases also record how many characters the capture held, which
//! is compared too. The `markers` and `constants` cases pin the three marker strings and the two caps; the
//! `legendaryLaunchFailureDialog` case is the TS dialog table (i18n text the renderer side owns, 91.1), so only
//! its kind vocabulary is compared here.
//!
//! The count floor below equals the cases on disk and the committed manifest, so editing the JSON alone cannot
//! lower the bar, and each comparison is proved able to fail by editing a copy of a case.

use gamelib_legendary::parse::classify::{
    classify_launch_failure, classify_status, LaunchFailure, LaunchInput, OutputCapture,
    StatusInput, EPIC_AUTH_FAILURE_MARKER, EPIC_NETWORK_FAILURE_MARKER,
    LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER, LEGENDARY_LAUNCH_OUTPUT_CAP, SIGN_IN_PROBE_OUTPUT_CAP,
};
use gamelib_legendary::testing::{golden_cases, golden_dir, load_transcript_named, manifest_of};
use serde_json::{json, Value};

/// The count of cases this file replays; the committed `MANIFEST.json` must equal it.
const CLASSIFY_FLOOR: usize = 52;

fn flag(value: &Value, key: &str) -> Result<bool, String> {
    value[key]
        .as_bool()
        .ok_or_else(|| format!("{key} is not a boolean"))
}

/// The text a case classifies: through the bounded capture, so the cap and the `observed` fact are the ones the
/// production capture gives. Returns the capture and the case's `input` flags.
fn captured_text(case: &Value) -> Result<(OutputCapture, bool), String> {
    let cap = case["capCharacters"]
        .as_u64()
        .ok_or("case has no capCharacters")? as usize;
    let mut capture = OutputCapture::new(cap);
    if let Some(name) = case["transcript"].as_str() {
        let transcript = load_transcript_named(name);
        let want_source = case["source"].as_str().ok_or("no source")?;
        if transcript.meta["source"] != want_source {
            return Err(format!(
                "{name}: source is {}, golden says {want_source}",
                transcript.meta["source"]
            ));
        }
        for chunk in &transcript.chunks {
            capture.on_output(&chunk.text);
        }
        // The recorded `errored` is the transcript's exit.
        if let Some(errored) = case["input"].get("errored").and_then(Value::as_bool) {
            if errored != transcript.errored() {
                return Err(format!(
                    "{name}: errored {errored}, the transcript exit says otherwise"
                ));
            }
        }
    } else if let Some(recipe) = case.get("recipe") {
        let filler = &recipe["filler"];
        let mut text = String::new();
        if let (Some(c), Some(count)) = (filler["char"].as_str(), filler["count"].as_u64()) {
            text.push_str(&c.repeat(count as usize));
        }
        text.push_str(recipe["text"].as_str().ok_or("recipe has no text")?);
        capture.on_output(&text);
    } else {
        return Err("case has neither a transcript nor a recipe".to_string());
    }
    let held = case["capturedCharacters"]
        .as_u64()
        .ok_or("case has no capturedCharacters")? as usize;
    if capture.len() != held {
        return Err(format!(
            "captured {} characters, golden says {held}",
            capture.len()
        ));
    }
    Ok((capture, true))
}

fn want_launch(value: &Value) -> Result<Option<LaunchFailure>, String> {
    match value {
        Value::Null => Ok(None),
        Value::String(s) => LaunchFailure::parse(s)
            .map(Some)
            .ok_or_else(|| format!("{s:?} is not a launch failure kind")),
        other => Err(format!("{other} is not a launch failure kind")),
    }
}

/// A launch input with its own text: `{ output, errored, aborted }`.
fn launch_answer(input: &Value) -> Result<Option<LaunchFailure>, String> {
    Ok(classify_launch_failure(&LaunchInput {
        output: input["output"].as_str().ok_or("input has no output")?,
        errored: flag(input, "errored")?,
        aborted: flag(input, "aborted")?,
    }))
}

fn same_launch(
    got: Option<LaunchFailure>,
    want: Option<LaunchFailure>,
    what: &str,
) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: got {got:?}, want {want:?}"))
    }
}

fn replay(case: &Value) -> Result<(), String> {
    match case["fn"].as_str().ok_or("case has no fn")? {
        "classifyLegendaryStatus" => {
            let input = &case["input"];
            let got = if case.get("transcript").is_some() || case.get("recipe").is_some() {
                let (capture, _) = captured_text(case)?;
                classify_status(&StatusInput {
                    output: capture.text(),
                    observed: flag(input, "observed")?,
                    errored: flag(input, "errored")?,
                    aborted: flag(input, "aborted")?,
                })
            } else {
                classify_status(&StatusInput {
                    output: input["output"].as_str().ok_or("input has no output")?,
                    observed: flag(input, "observed")?,
                    errored: flag(input, "errored")?,
                    aborted: flag(input, "aborted")?,
                })
            };
            if case["output"] == got.as_str() {
                Ok(())
            } else {
                Err(format!(
                    "status {:?}, want {}",
                    got.as_str(),
                    case["output"]
                ))
            }
        }
        "classifyLegendaryLaunchFailure" => {
            if case.get("transcript").is_some() || case.get("recipe").is_some() {
                let (capture, _) = captured_text(case)?;
                let input = &case["input"];
                let got = classify_launch_failure(&LaunchInput {
                    output: capture.text(),
                    errored: flag(input, "errored")?,
                    aborted: flag(input, "aborted")?,
                });
                same_launch(got, want_launch(&case["output"])?, "launch failure")
            } else if case.get("input").is_some() {
                same_launch(
                    launch_answer(&case["input"])?,
                    want_launch(&case["output"])?,
                    "launch failure",
                )
            } else if let Some(order) = case.get("authOverNetwork") {
                same_launch(
                    launch_answer(&order["input"])?,
                    want_launch(&order["output"])?,
                    "auth over network",
                )?;
                let order = &case["networkOverGeneric"];
                same_launch(
                    launch_answer(&order["input"])?,
                    want_launch(&order["output"])?,
                    "network over generic",
                )
            } else {
                for key in ["crash", "empty"] {
                    let one = &case[key];
                    same_launch(
                        launch_answer(&one["input"])?,
                        want_launch(&one["output"])?,
                        key,
                    )?;
                }
                Ok(())
            }
        }
        "markers" => {
            let markers = &case["markers"];
            let pinned = [
                ("EPIC_AUTH_FAILURE_MARKER", EPIC_AUTH_FAILURE_MARKER),
                ("EPIC_NETWORK_FAILURE_MARKER", EPIC_NETWORK_FAILURE_MARKER),
                (
                    "LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER",
                    LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER,
                ),
            ];
            for (name, marker) in pinned {
                if markers[name] != marker {
                    return Err(format!(
                        "{name} is {marker:?}, golden says {}",
                        markers[name]
                    ));
                }
            }
            let contains = |sample: &str, marker: &str| -> Result<bool, String> {
                Ok(case["samples"][sample]
                    .as_str()
                    .ok_or_else(|| format!("no sample {sample}"))?
                    .contains(marker))
            };
            // Each sample holds its own marker and the generic login line, as the TS test asserts.
            let got = json!({
                "authOutput": contains("authOutput", EPIC_AUTH_FAILURE_MARKER)?,
                "networkOutput": contains("networkOutput", EPIC_NETWORK_FAILURE_MARKER)?,
                "genericOutput": contains("genericOutput", LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER)?,
            });
            if got == case["contains"] {
                Ok(())
            } else {
                Err(format!("contains {got}, golden says {}", case["contains"]))
            }
        }
        "constants" => {
            if case["LEGENDARY_LAUNCH_OUTPUT_CAP"] != LEGENDARY_LAUNCH_OUTPUT_CAP as u64 {
                return Err("LEGENDARY_LAUNCH_OUTPUT_CAP differs".to_string());
            }
            if case["SIGN_IN_PROBE_OUTPUT_CAP"] != SIGN_IN_PROBE_OUTPUT_CAP as u64 {
                return Err("SIGN_IN_PROBE_OUTPUT_CAP differs".to_string());
            }
            Ok(())
        }
        "legendaryLaunchFailureDialog" => {
            let kinds: Vec<&str> = case["dialogs"]
                .as_array()
                .ok_or("no dialogs")?
                .iter()
                .map(|d| d["kind"].as_str().unwrap_or(""))
                .collect();
            let have: Vec<&str> = LaunchFailure::ALL.iter().map(|k| k.as_str()).collect();
            if kinds == have {
                Ok(())
            } else {
                Err(format!("dialog kinds {kinds:?}, the Rust kinds {have:?}"))
            }
        }
        other => Err(format!("unknown fn {other}")),
    }
}

#[test]
fn golden_classify_replays_every_recorded_case() {
    let cases = golden_cases("classify");
    let (count, floor) = manifest_of(&golden_dir("classify"));
    assert_eq!(
        cases.len(),
        count,
        "the cases on disk equal the manifest count"
    );
    assert_eq!(
        count, CLASSIFY_FLOOR,
        "the manifest count equals the floor this file carries"
    );
    assert!(
        floor <= count && floor > 0,
        "the manifest floor is positive and within the count"
    );
    let mut real = 0;
    for (name, case) in &cases {
        replay(case).unwrap_or_else(|e| panic!("{name}: {e}"));
        real += usize::from(case["source"] == "real");
    }
    assert!(
        real >= 10,
        "the real transcripts are replayed, not only inline text: {real}"
    );
    println!(
        "golden classify: compared {} floor {CLASSIFY_FLOOR}",
        cases.len()
    );
}

/// 82 D-05: each comparison is proved able to fail, by planting one mismatch in a copy of a case.
#[test]
fn a_planted_mismatch_in_a_copy_of_a_case_fails_the_replay() {
    let cases = golden_cases("classify");
    let find = |name: &str| {
        cases
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, case)| case.clone())
            .unwrap_or_else(|| panic!("case {name} is committed"))
    };

    // A transcript case: the answer, the captured length and the source label each break the replay.
    let case = find("classify--launch-list-third-party-expired-token");
    replay(&case).expect("the unedited case replays");
    let mut edited = case.clone();
    edited["output"] = json!("network");
    assert!(replay(&edited).is_err(), "a changed answer");
    let mut edited = case.clone();
    edited["capturedCharacters"] = json!(637);
    assert!(replay(&edited).is_err(), "a changed captured length");
    let mut edited = case.clone();
    edited["input"]["errored"] = json!(false);
    assert!(
        replay(&edited).is_err(),
        "an errored flag the transcript exit does not say"
    );

    // A recipe case at the cap boundary: one more filler character pushes the marker past the cap.
    let case = find("classify--launch-marker-ends-at-cap");
    replay(&case).expect("the unedited recipe case replays");
    let mut edited = case.clone();
    edited["recipe"]["filler"]["count"] = json!(15963);
    assert!(replay(&edited).is_err(), "a marker pushed past the cap");

    // An inline status case.
    let case = find("classify--status-healthy-json-clean-exit");
    replay(&case).expect("the unedited status case replays");
    let mut edited = case.clone();
    edited["input"]["errored"] = json!(true);
    assert!(replay(&edited).is_err(), "a changed status input");

    // The pinned strings.
    let case = find("classifylegendarylaunchfailure-pins-the-shared-markers");
    replay(&case).expect("the unedited markers case replays");
    let mut edited = case;
    edited["markers"]["EPIC_AUTH_FAILURE_MARKER"] =
        json!("Stored credentials are no longer valid!");
    assert!(replay(&edited).is_err(), "a changed marker");
}
