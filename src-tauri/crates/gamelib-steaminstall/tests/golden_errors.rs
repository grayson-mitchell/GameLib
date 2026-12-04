//! Replays `golden/errors` (90.1-06, recorded from `depotErrors.ts`, `depotDecodeErrors.ts`,
//! `depotRust/errorMap.ts`, `depot/outcome.ts` and `describeDepotFailure`) against `errors.rs`.
//!
//! A step's `op` names the TypeScript function and its `input` the value it was handed; an error input
//! is typed (`{ form: error | string | object | value | undefined }`) so the replay rebuilds the exact
//! thrown value. A classification compares `key`, `default`, `params`, `action` and `classifiedKey`
//! as recorded.
//!
//! `rendered` is compared through the one difference between the two runs. The oracle ran with no
//! i18n catalog, and an uninitialised i18next answers the lookup key, so the recording's `rendered` is
//! the key. The Rust replay runs with an empty `Catalog`, which answers the inline default with the
//! params interpolated (what a user with no catalog entry sees). So the replay asserts the recording's
//! `rendered` is its key, the Rust `rendered` is the recorded default (`defaultValue_one` for a count
//! of one) with `{{count}}` filled in, and the Rust `message` is its `rendered` followed by exactly the
//! text the TS appended to its own (the depot branches' ` (<error text>)`).

mod common;

use common::*;
use std::path::Path;

use gamelib_depot::outcome::{Failure, Outcome};
use gamelib_i18n::Catalog;
use gamelib_steaminstall::errors::{
    classify_depot_error, classify_rust_failure, describe_depot_failure,
    format_download_failure_summary, is_decode_stage_error, is_non_retryable_depot_error,
    is_stall_error, rust_failure_to_error, rust_failures_to_depot_failures,
    rust_outcome_to_depot_outcome, select_primary_depot_failure, ClassifiedError,
    DepotDownloadFailure, Thrown, COPIES, STALLED,
};
use serde_json::{json, Map, Value};

fn parse<T: serde::de::DeserializeOwned>(value: &Value, what: &str) -> Result<T, String> {
    serde_json::from_value(value.clone()).map_err(|e| format!("{what}: {e}"))
}

/// A recorded error input as the value the TS was handed.
fn thrown(input: &Value) -> Result<Thrown, String> {
    match input["form"].as_str() {
        Some("error") => Ok(Thrown::Error {
            message: input["message"].as_str().unwrap_or_default().to_string(),
            props: input["props"].as_object().cloned().unwrap_or_default(),
        }),
        Some("string") => Ok(Thrown::Text(
            input["text"].as_str().unwrap_or_default().to_string(),
        )),
        Some("object") => input["value"]
            .as_object()
            .cloned()
            .map(Thrown::Object)
            .ok_or_else(|| "an object form without an object".to_string()),
        Some("value") => Ok(match &input["value"] {
            Value::String(s) => Thrown::Text(s.clone()),
            Value::Object(map) => Thrown::Object(map.clone()),
            other => Thrown::Value(other.clone()),
        }),
        Some("undefined") => Ok(Thrown::Undefined),
        other => Err(format!(
            "an input form this replay does not know: {other:?}"
        )),
    }
}

/// How the harness wrote a thrown `Error`: `{ error: { name, message, props } }`.
fn encode_thrown(err: &Thrown) -> Result<Value, String> {
    match err {
        Thrown::Error { message, props } => Ok(json!({
            "error": { "name": "Error", "message": message, "props": props }
        })),
        other => Err(format!(
            "the harness records only Error causes, got {other:?}"
        )),
    }
}

fn decode_failure(value: &Value) -> Result<DepotDownloadFailure, String> {
    let cause = match value.get("cause") {
        None | Some(Value::Null) => None,
        Some(cause) => Some(thrown(cause)?),
    };
    Ok(DepotDownloadFailure {
        file: value["file"].as_str().unwrap_or_default().to_string(),
        error: value["error"].as_str().unwrap_or_default().to_string(),
        cause,
        run_scoped: value["scope"] == "run",
    })
}

fn encode_failure(f: &DepotDownloadFailure) -> Result<Value, String> {
    let mut out = Map::new();
    out.insert("file".into(), json!(f.file));
    out.insert("error".into(), json!(f.error));
    if let Some(cause) = &f.cause {
        out.insert("cause".into(), encode_thrown(cause)?);
    }
    if f.run_scoped {
        out.insert("scope".into(), json!("run"));
    }
    Ok(Value::Object(out))
}

fn decode_failures(value: &Value) -> Result<Vec<DepotDownloadFailure>, String> {
    value
        .as_array()
        .ok_or("failures is not an array")?
        .iter()
        .map(decode_failure)
        .collect()
}

/// What an empty catalog renders for a recorded `t` call: the default (or `defaultValue_one` for a
/// count of 1) with `{{count}}` filled in. Written out here, independent of `errors.rs`.
fn empty_catalog_rendering(default: &str, params: &Value) -> String {
    let Some(count) = params.get("count") else {
        return default.to_string();
    };
    let template = match (count.as_f64(), params["defaultValue_one"].as_str()) {
        (Some(1.0), Some(one)) => one,
        _ => default,
    };
    let text = match count {
        Value::Null => String::new(),
        other => other.to_string(),
    };
    template.replace("{{count}}", &text)
}

/// Compares one `t` call: `key`, `default`, `params` and `rendered` (see the module doc). Answers the
/// text the TS appended after its rendering, so the caller can check the message.
fn compare_copy(rust: &ClassifiedError, want: &Value, problems: &mut Vec<String>) {
    let params = rust
        .params
        .clone()
        .map(Value::Object)
        .unwrap_or(Value::Null);
    let got = json!({ "key": rust.key, "default": rust.default, "params": params });
    let wanted =
        json!({ "key": want["key"], "default": want["default"], "params": want["params"] });
    if got != wanted {
        problems.push(format!(
            "the t call: recorded {wanted}, the Rust made {got}"
        ));
    }
    if want["rendered"] != want["key"] {
        problems.push(format!(
            "the recording's no-catalog rendering is not its key: {}",
            want["rendered"]
        ));
    }
    let expected = empty_catalog_rendering(
        want["default"].as_str().unwrap_or_default(),
        &want["params"],
    );
    if rust.rendered != expected {
        problems.push(format!(
            "rendered: the empty catalog should answer {expected:?}, the Rust rendered {:?}",
            rust.rendered
        ));
    }
}

/// The text the TS appended to its rendering in `message` (empty for a plain copy).
fn suffix_of(message: &str, rendered: &str) -> Result<String, String> {
    message
        .strip_prefix(rendered)
        .map(str::to_string)
        .ok_or_else(|| format!("the recorded message {message:?} does not start with {rendered:?}"))
}

fn compare_classified(rust: &ClassifiedError, want: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    compare_copy(rust, want, &mut problems);
    if rust.action.as_str() != want["action"] {
        problems.push(format!(
            "action: recorded {}, the Rust answered {}",
            want["action"],
            rust.action.as_str()
        ));
    }
    if rust.classified_key != want["classifiedKey"] {
        problems.push(format!(
            "classifiedKey: recorded {}, the Rust answered {}",
            want["classifiedKey"], rust.classified_key
        ));
    }
    let recorded = want["message"].as_str().unwrap_or_default();
    let rendered = want["rendered"].as_str().unwrap_or_default();
    match suffix_of(recorded, rendered) {
        Ok(suffix) => {
            let expected = format!("{}{suffix}", rust.rendered);
            if rust.message != expected {
                problems.push(format!(
                    "message: expected {expected:?}, the Rust composed {:?}",
                    rust.message
                ));
            }
        }
        Err(e) => problems.push(e),
    }
    problems
}

fn compare_outcome(input: &Value, want: &Value, catalog: &Catalog) -> Result<Vec<String>, String> {
    let outcome: Outcome = parse(&input["outcome"], "outcome")?;
    let skipped: Option<Vec<String>> = parse(&input["skippedDepots"], "skippedDepots")?;
    let rust = rust_outcome_to_depot_outcome(&outcome, skipped, catalog);
    let mut problems = Vec::new();
    let copies = want["copies"].as_array().cloned().unwrap_or_default();
    let mut expected = want["outcome"].clone();
    match (&rust.classified, copies.as_slice()) {
        (None, []) => {}
        (Some(classified), [copy]) => {
            compare_copy(classified, copy, &mut problems);
            let recorded = expected["error"].as_str().unwrap_or_default();
            let suffix = suffix_of(recorded, copy["rendered"].as_str().unwrap_or_default())?;
            expected["error"] = json!(format!("{}{suffix}", classified.rendered));
        }
        (got, want) => problems.push(format!(
            "copies: recorded {} t call(s), the Rust classified {}",
            want.len(),
            got.is_some()
        )),
    }
    let got = serde_json::to_value(&rust).map_err(|e| e.to_string())?;
    if got != expected {
        problems.push(format!(
            "outcome: expected {expected}, the Rust answered {got}"
        ));
    }
    Ok(problems)
}

/// Replays one step; `Ok` holds its problems.
fn run_step(step: &Step, catalog: &Catalog) -> Result<Vec<String>, String> {
    let input = step.input();
    let want = step.result();
    let same = |got: Value| -> Vec<String> {
        if &got == want {
            Vec::new()
        } else {
            vec![format!(
                "the Rust answered {got}, the recording says {want}"
            )]
        }
    };
    Ok(match step.op() {
        "classifyDepotError" => {
            compare_classified(&classify_depot_error(&thrown(input)?, catalog), want)
        }
        "classifyRustFailure" => {
            let failure: Failure = parse(input, "failure")?;
            compare_classified(&classify_rust_failure(&failure, catalog), want)
        }
        "isNonRetryableDepotError" => same(json!(is_non_retryable_depot_error(&thrown(input)?))),
        "isDecodeStageError" => same(json!(is_decode_stage_error(&thrown(input)?))),
        "isStallError" => same(json!(is_stall_error(&thrown(input)?))),
        "describeDepotFailure" => same(json!(describe_depot_failure(&thrown(input)?))),
        "rustFailureToError" => {
            let failure: Failure = parse(input, "failure")?;
            same(encode_thrown(&rust_failure_to_error(&failure))?)
        }
        "rustFailuresToDepotFailures" => {
            let failures: Vec<Failure> = parse(input, "failures")?;
            let out = rust_failures_to_depot_failures(&failures)
                .iter()
                .map(encode_failure)
                .collect::<Result<Vec<_>, _>>()?;
            same(Value::Array(out))
        }
        "selectPrimaryDepotFailure" => {
            let failures = decode_failures(input)?;
            same(match select_primary_depot_failure(&failures) {
                Ok(primary) => encode_failure(primary)?,
                Err(thrown) => json!({ "throws": thrown }),
            })
        }
        "formatDownloadFailureSummary" => {
            let failures = decode_failures(&input["failures"])?;
            same(
                match format_download_failure_summary(
                    input["appId"].as_str().unwrap_or_default(),
                    &failures,
                    input["classificationKey"].as_str().unwrap_or_default(),
                ) {
                    Ok(line) => json!(line),
                    Err(thrown) => json!({ "throws": thrown }),
                },
            )
        }
        "rustOutcomeToDepotOutcome" => compare_outcome(input, want, catalog)?,
        other => return Err(format!("an op this replay does not know: {other}")),
    })
}

/// Replays one case; every problem names the case and the step.
fn replay(case: &Case) -> Vec<String> {
    let catalog = Catalog::default();
    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        let at = format!("{} step {index} ({})", case.id, step.op());
        if !step.rust().is_empty() || !step.emits().is_empty() || !step.bus().is_empty() {
            problems.push(format!(
                "{at}: recorded a call or an emit; the error map is pure"
            ));
        }
        match run_step(step, &catalog) {
            Ok(found) => problems.extend(found.into_iter().map(|p| format!("{at}: {p}"))),
            Err(e) => problems.push(format!("{at}: {e}")),
        }
    }
    problems
}

#[test]
fn every_errors_case_classifies_and_words_what_the_typescript_did() {
    let (cases, manifest) = load_family("errors").expect("golden/errors loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    let mut classified = 0;
    for case in &cases {
        assert_eq!(case.family(), "errors");
        classified += case
            .steps()
            .iter()
            .filter(|s| s.op() == "classifyDepotError" || s.op() == "classifyRustFailure")
            .count();
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    assert!(compared >= manifest.floor, "the family is above its floor");
    assert!(classified > 0, "the family classifies something");
    report("errors", compared, manifest.floor);
}

/// A key the catalogue does not hold answers the default it was given.
fn has_key(catalog: &Catalog, key: &str) -> bool {
    const MISSING: &str = "\u{0}missing";
    catalog.t(key, MISSING, &Map::new()) != MISSING
}

#[test]
fn every_classifier_key_exists_in_the_en_catalogue() {
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
    assert!(
        locales.join("en").is_dir(),
        "public/locales/en is where the shipped catalogue lives"
    );
    let en = Catalog::load(&locales, "en");
    let mut missing = Vec::new();
    for copy in COPIES {
        // The stall copy is a plural lookup: i18next reads `<key>_one` / `<key>_other`.
        let keys = if copy == STALLED {
            vec![format!("{}_one", copy.key), format!("{}_other", copy.key)]
        } else {
            vec![copy.key.to_string()]
        };
        for key in keys {
            if !has_key(&en, &key) {
                missing.push(key);
            }
        }
    }
    assert!(
        missing.is_empty(),
        "classifier keys absent from public/locales/en (no new key may be added): {missing:?}"
    );
}

#[test]
fn the_en_catalogue_renders_the_stall_copy_by_count() {
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
    let en = Catalog::load(&locales, "en");
    let one = classify_depot_error(&gamelib_steaminstall::errors::stall_error("x", 60_000), &en);
    assert!(one.message.contains("1 minute "), "{}", one.message);
    let ten = classify_depot_error(
        &gamelib_steaminstall::errors::stall_error("x", 600_000),
        &en,
    );
    assert!(ten.message.contains("10 minutes "), "{}", ten.message);
}
