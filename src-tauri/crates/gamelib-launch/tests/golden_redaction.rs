//! The Rust replay of the redaction goldens 88.2-03 recorded from the TypeScript (`golden/redaction`):
//! `getRunnerCallWithoutCredentials` over each `redact` vector, and the gog and nile `authLogSanitizer`
//! over each `sanitize-*` vector (D-02, T-88.2-41, T-88.2-42).
//!
//! A `redact` vector is run with the pinned base environment as GameLib's own (the three variables the TS
//! oracle pinned; no vector names a home variable) and compared with the recorded line byte for byte. A
//! `sanitize-*` vector is run through the sanitizer it is named for. A count floor lives here next to the
//! replay, so editing `vectors.json` alone cannot lower the bar.
//!
//! The PowerShell branch is compared under the `powershell-verbatim-literals` delta (quick 261129-21p): the TS
//! wrapped each argument of the `-ArgumentList` string as a double-quoted (expandable) PowerShell string, Rust
//! writes a single-quoted (verbatim) one. The recorded vectors stay as the TS wrote them; the replay rewrites each
//! `redact` vector's argv and its recorded line through `tests/ps_oracle/mod.rs`, which calls no `gamelib_launch`
//! function, and `VERBATIM_VECTORS` pins how many vectors that is.
//!
//! The two repeated-flag vectors are compared under the `repeated-flag-equals-form-and-credential-env-redacted`
//! delta (quick 261129-21u): the TS redacted only the value after the first occurrence of a flag and left the
//! second in the clear, the Rust redacts every occurrence. The recorded vectors stay byte for byte as the TS
//! wrote them; the replay swaps the leaked value for `<redacted>` with its own literals below, and imports no
//! production constant.
//!
//! The `powershell-value-spans-a-line-terminator` delta (quick 261204-7jf) lets a PowerShell-wrapped value span a
//! line terminator, redacted up to its closing text, where the TS left it in the clear. No recorded vector holds a
//! line terminator, so it changes no comparison: all 88 compare as before, and
//! `the_line_terminator_delta_is_recorded_and_no_recorded_vector_holds_one` pins that.
//!
//! The `auth-sanitizers-redact-at-any-depth-and-add-no-key` delta (quick 261204-l6v) makes the gog and nile
//! sanitizers redact their keys at any depth and add no key the line does not hold. 18 of the 34 sanitize
//! vectors compare with the delta's answers, test-side literals in `SANITIZER_DELTA_VECTORS`, and `vectors.json`
//! stays byte for byte as the TS wrote it. The other 70 vectors compare as recorded, and `REDACTION_FLOOR` stays
//! 88. `every_sanitize_answer_redacts_exactly_the_token_keys_its_input_holds` re-derives every sanitize
//! answer's redaction count and key paths from the input with serde_json, sharing no code with the product.
//!
//! The `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value` delta (quick 261204-nne) makes the gog and
//! nile sanitizers answer a chunk that is not one JSON value line by line, after the whole-chunk parse. 2 of the
//! 34 sanitize vectors (`two-objects-in-one-chunk`, gog and nile) compare with its answers, test-side literals in
//! `LINE_BY_LINE_DELTA_VECTORS`; 18 compare under the l6v delta, and the other 14 sanitize vectors and the 54
//! redact vectors compare as recorded. The oracle checks a chunk that does not parse whole line by line.
//!
//! The `auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses` delta (quick 261205-8rk) makes
//! the gog and nile sanitizers hold a line cut by a read until its LF, and answer each run of lines that do not
//! parse by key. 2 of the 34 sanitize vectors (`truncated-json`, gog and nile) compare with its answers,
//! test-side literals in `BY_KEY_DELTA_VECTORS`; 18 compare under the l6v delta, 2 under the nne delta, and the
//! other 12 sanitize vectors and the 54 redact vectors compare as recorded. Holding across reads changes no
//! vector, because each vector is one read. The oracle checks a by-key line.
//!
//! The `comet-account-flags-redacted` delta (quick 261227-hqf) adds comet's `--user-id` and `--username` to the
//! credential flags: the GOG account reached `gamelib.log` through comet's command line. No recorded vector holds
//! either flag, so no comparison changes; `the_comet_account_delta_is_recorded_and_no_recorded_vector_holds_a_flag`
//! pins that.
//!
//! The `epic-save-path-redacted` delta (quick 261229-c3i) adds legendary's `--save-path` to the redacted flags: an Epic
//! save folder can end in the account id. No recorded vector holds it either;
//! `the_save_path_delta_is_recorded_and_no_recorded_vector_holds_the_flag` pins that.
//!
//! The manifest (`MANIFEST.json`, count and floor of the file as recorded) is checked against the list and
//! against the floor here, so a vector dropped from the file fails the replay by name of the count.

mod ps_oracle;

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use gamelib_launch::runner::redact::get_runner_call_without_credentials;
use gamelib_launch::runner::sanitize::LogSanitizer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// The delta quick 261129-21u records in `deltas.json` (a test-side literal, never a production constant).
const REDACTION_DELTA: &str = "repeated-flag-equals-form-and-credential-env-redacted";

/// The delta quick 261204-7jf records in `deltas.json` (a test-side literal, never a production constant).
const LINE_TERMINATOR_DELTA: &str = "powershell-value-spans-a-line-terminator";

/// The delta quick 261204-l6v records in `deltas.json` (a test-side literal, never a production constant).
const SANITIZER_DELTA: &str = "auth-sanitizers-redact-at-any-depth-and-add-no-key";

/// The delta quick 261227-hqf records in `deltas.json` (a test-side literal, never a production constant).
const COMET_ACCOUNT_DELTA: &str = "comet-account-flags-redacted";

/// The delta quick 261229-c3i records in `deltas.json` (a test-side literal, never a production constant).
const SAVE_PATH_DELTA: &str = "epic-save-path-redacted";

/// The flag the `epic-save-path-redacted` delta adds after comet's two.
const SAVE_PATH_FLAG: &str = "--save-path";

/// The credential flags the TypeScript knew, which the recording holds a plain and a PowerShell vector for.
const RECORDED_FLAGS: [&str; 8] = [
    "--code",
    "--token",
    "--code-verifier",
    "--password",
    "--serial",
    "--client-id",
    "--access-token",
    "--refresh-token",
];
/// Comet's two account flags, which the `comet-account-flags-redacted` delta adds after them.
const COMET_ACCOUNT_FLAGS: [&str; 2] = ["--user-id", "--username"];

/// The sanitize vectors the `auth-sanitizers-redact-at-any-depth-and-add-no-key` delta changes, each with the
/// line the delta answers (test-side literals written by hand from each vector's input; each answer ends
/// with one LF).
const SANITIZER_DELTA_VECTORS: [(&str, &str); 18] = [
    (
        "sanitize-gog-some-keys-absent",
        "{\"access_token\":\"<redacted>\",\"other\":\"kept\"}\n",
    ),
    (
        "sanitize-gog-no-token-keys",
        "{\"other\":\"kept\",\"count\":2}\n",
    ),
    ("sanitize-gog-empty-object", "{}\n"),
    (
        "sanitize-gog-nested-objects",
        "{\"outer\":{\"access_token\":\"<redacted>\",\"deep\":{\"session_id\":\"<redacted>\"}},\"refresh_token\":\"<redacted>\"}\n",
    ),
    (
        "sanitize-gog-key-order-other-than-replaced",
        "{\"zebra\":1,\"refresh_token\":\"<redacted>\",\"apple\":2,\"access_token\":\"<redacted>\",\"mid\":3}\n",
    ),
    (
        "sanitize-gog-numbers-keep-json-formatting",
        "{\"big\":12345678901234567000,\"float\":1,\"exp\":1000,\"neg\":0,\"small\":0.000001,\"n\":3}\n",
    ),
    (
        "sanitize-gog-unicode-escapes-decoded",
        "{\"access_token\":\"<redacted>\",\"name\":\"caf\u{e9} \u{1f600}\",\"slash\":\"a/b\"}\n",
    ),
    (
        "sanitize-gog-duplicate-key-last-wins",
        "{\"access_token\":\"<redacted>\",\"x\":1}\n",
    ),
    (
        "sanitize-gog-pretty-printed-input",
        "{\"access_token\":\"<redacted>\",\"x\":[1,2]}\n",
    ),
    (
        "sanitize-nile-some-keys-absent",
        "{\"url\":\"<redacted>\",\"other\":\"kept\"}\n",
    ),
    (
        "sanitize-nile-no-token-keys",
        "{\"other\":\"kept\",\"count\":2}\n",
    ),
    ("sanitize-nile-empty-object", "{}\n"),
    (
        "sanitize-nile-nested-objects",
        "{\"outer\":{\"url\":\"<redacted>\",\"deep\":{\"code_verifier\":\"<redacted>\"}},\"serial\":\"<redacted>\"}\n",
    ),
    (
        "sanitize-nile-key-order-other-than-replaced",
        "{\"zebra\":1,\"serial\":\"<redacted>\",\"apple\":2,\"url\":\"<redacted>\",\"mid\":3}\n",
    ),
    (
        "sanitize-nile-numbers-keep-json-formatting",
        "{\"big\":12345678901234567000,\"float\":1,\"exp\":1000,\"neg\":0,\"small\":0.000001,\"n\":3}\n",
    ),
    (
        "sanitize-nile-unicode-escapes-decoded",
        "{\"url\":\"<redacted>\",\"name\":\"caf\u{e9} \u{1f600}\",\"slash\":\"a/b\"}\n",
    ),
    (
        "sanitize-nile-duplicate-key-last-wins",
        "{\"url\":\"<redacted>\",\"x\":1}\n",
    ),
    (
        "sanitize-nile-pretty-printed-input",
        "{\"url\":\"<redacted>\",\"x\":[1,2]}\n",
    ),
];

/// The delta quick 261204-nne records in `deltas.json` (a test-side literal, never a production constant).
const LINE_BY_LINE_DELTA: &str = "auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value";

/// The sanitize vectors the `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value` delta changes, each
/// with the chunk the delta answers (test-side literals written by hand from each vector's input; each line
/// ends with one LF).
const LINE_BY_LINE_DELTA_VECTORS: [(&str, &str); 2] = [
    (
        "sanitize-gog-two-objects-in-one-chunk",
        "{\"access_token\":\"<redacted>\"}\n{\"session_id\":\"<redacted>\"}\n",
    ),
    (
        "sanitize-nile-two-objects-in-one-chunk",
        "{\"url\":\"<redacted>\"}\n{\"code_verifier\":\"<redacted>\"}\n",
    ),
];

/// The delta quick 261205-8rk records in `deltas.json` (a test-side literal, never a production constant).
const BY_KEY_DELTA: &str = "auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses";

/// The sanitize vectors the `auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses` delta
/// changes, each with the text the delta answers (test-side literals written by hand from each vector's
/// input; the input has no LF, so neither does the answer).
const BY_KEY_DELTA_VECTORS: [(&str, &str); 2] = [
    (
        "sanitize-gog-truncated-json",
        "{\"access_token\":\"<redacted>\"",
    ),
    ("sanitize-nile-truncated-json", "{\"url\":\"<redacted>\""),
];

/// The vectors the delta changes, each with the value the TS left in the clear (test-side literals).
const REPEATED_FLAG_VECTORS: [(&str, &str); 2] = [
    ("redact-plain-repeated-flag", "second-synth"),
    ("redact-ps-repeated-flag", "second-synth"),
];

/// The vectors this replay compares: all of `golden/redaction` (54 redaction, 34 sanitizer). A later edit
/// may raise this, never lower it.
const REDACTION_FLOOR: usize = 88;

fn redaction_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/redaction")
}

fn check_floor(what: &str, count: usize, floor: usize) -> Result<(), String> {
    if count < floor {
        return Err(format!(
            "{what}: scanned {count}, below the floor of {floor}"
        ));
    }
    Ok(())
}

/// An object read in the order the file lists it, a JSON `null` kept as `None` (the TS `undefined`).
/// A sorted map would list the environment in another order than the TS did.
#[derive(Debug, Default)]
struct OrderedEnv(Vec<(String, Option<String>)>);

impl<'de> Deserialize<'de> for OrderedEnv {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<OrderedEnv, D::Error> {
        struct Pairs;
        impl<'de> Visitor<'de> for Pairs {
            type Value = OrderedEnv;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of strings and nulls")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<OrderedEnv, A::Error> {
                let mut out = Vec::new();
                while let Some(pair) = map.next_entry::<String, Option<String>>()? {
                    out.push(pair);
                }
                Ok(OrderedEnv(out))
            }
        }
        deserializer.deserialize_map(Pairs)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    /// A `redact` vector's argv, or an object standing for a legendary command (see `converts`).
    command: Option<Value>,
    /// What the legendary command object converts to, as argv.
    #[serde(default)]
    converts: Vec<String>,
    runner_path: Option<String>,
    #[serde(default)]
    env: OrderedEnv,
    /// A `sanitize-*` vector's chunk.
    line: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Vector {
    name: String,
    kind: String,
    input: Input,
    output: String,
}

fn load_vectors() -> Vec<Vector> {
    let path = redaction_dir().join("vectors.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

/// GameLib's own environment as the TS oracle pinned it: the three fixed variables.
fn own_env() -> BTreeMap<String, String> {
    [
        ("PATH", "/usr/bin:/bin"),
        ("LANG", "C.UTF-8"),
        ("USER", "gamelib-oracle"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

/// The argv a `redact` vector recorded, as the TS wrote it.
fn recorded_argv(vector: &Vector) -> Result<Vec<String>, String> {
    match &vector.input.command {
        Some(Value::Array(items)) => Ok(items
            .iter()
            .map(|v| v.as_str().unwrap_or_default().to_string())
            .collect()),
        // The legendary command object: the adapter converts it to argv before the call.
        Some(_) => Ok(vector.input.converts.clone()),
        None => Err(format!("{}: a redact vector with no command", vector.name)),
    }
}

/// The line the replay expects of `vector`: a `redact` vector's recorded line under the
/// `powershell-verbatim-literals` delta, a sanitize vector the `auth-sanitizers-redact-at-any-depth-and-add-no-key`
/// delta changes as `SANITIZER_DELTA_VECTORS` answers it, a sanitize vector the
/// `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value` delta changes as `LINE_BY_LINE_DELTA_VECTORS`
/// answers it, a sanitize vector the `auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses`
/// delta changes as `BY_KEY_DELTA_VECTORS` answers it, anything else as recorded.
fn wanted_output(vector: &Vector) -> String {
    if vector.kind == "redact" {
        let line = ps_oracle::verbatim_recorded(&vector.output, true);
        match REPEATED_FLAG_VECTORS
            .iter()
            .find(|(name, _)| *name == vector.name)
        {
            // The TS left the second value in the clear; the delta redacts it.
            Some((name, leaked)) => {
                assert_eq!(
                    line.matches(leaked).count(),
                    1,
                    "{name}: the recording must hold {leaked} exactly once"
                );
                line.replace(leaked, "<redacted>")
            }
            None => line,
        }
    } else {
        match SANITIZER_DELTA_VECTORS
            .iter()
            .chain(LINE_BY_LINE_DELTA_VECTORS.iter())
            .chain(BY_KEY_DELTA_VECTORS.iter())
            .find(|(name, _)| *name == vector.name)
        {
            Some((_, answered)) => (*answered).to_string(),
            None => vector.output.clone(),
        }
    }
}

/// What the TS answered for `vector`, as Rust answers it. `Err` names a kind the replay does not know,
/// so a new kind in the file fails by name instead of passing unchecked.
fn answer(vector: &Vector) -> Result<String, String> {
    let input = &vector.input;
    match vector.kind.as_str() {
        "redact" => {
            let command: Vec<String> = recorded_argv(vector)?
                .iter()
                .map(|text| ps_oracle::verbatim_recorded(text, false))
                .collect();
            // An undefined value prints as nothing: no own value is `undefined`, so it is always listed.
            let env: Vec<(String, String)> = input
                .env
                .0
                .iter()
                .map(|(k, v)| (k.clone(), v.clone().unwrap_or_default()))
                .collect();
            let runner_path = input
                .runner_path
                .as_deref()
                .ok_or_else(|| format!("{}: a redact vector with no runnerPath", vector.name))?;
            Ok(get_runner_call_without_credentials(
                &command,
                &env,
                &own_env(),
                runner_path,
            ))
        }
        "sanitize-gog" | "sanitize-nile" => {
            let sanitizer = if vector.kind == "sanitize-gog" {
                LogSanitizer::GogAuth
            } else {
                LogSanitizer::NileAuth
            };
            let line = input
                .line
                .as_deref()
                .ok_or_else(|| format!("{}: a sanitize vector with no line", vector.name))?;
            Ok(sanitizer.apply(line))
        }
        other => Err(format!("{}: unknown vector kind {other}", vector.name)),
    }
}

#[derive(Debug, Deserialize)]
struct Manifest {
    count: usize,
    floor: usize,
}

#[test]
fn the_manifest_matches_the_list_and_the_floor() {
    let path = redaction_dir().join("MANIFEST.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let manifest: Manifest =
        serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let vectors = load_vectors();
    assert_eq!(manifest.count, vectors.len(), "MANIFEST count");
    assert_eq!(manifest.floor, REDACTION_FLOOR, "MANIFEST floor");
    let names: std::collections::BTreeSet<&str> = vectors.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names.len(), vectors.len(), "vector names are unique");
    // The production list is the eight recorded flags, then comet's two, then the save path.
    assert_eq!(
        gamelib_launch::runner::redact::SENSITIVE_FLAGS.to_vec(),
        RECORDED_FLAGS
            .iter()
            .chain(COMET_ACCOUNT_FLAGS.iter())
            .chain([&SAVE_PATH_FLAG])
            .copied()
            .collect::<Vec<_>>()
    );
    // Every recorded flag has a plain and a PowerShell vector that answers `<redacted>`.
    for flag in RECORDED_FLAGS {
        let plain = vectors.iter().any(|v| {
            matches!(&v.input.command, Some(Value::Array(a)) if a.iter().any(|p| p == flag))
                && v.input.runner_path.as_deref() != Some("powershell")
                && v.output.contains("<redacted>")
        });
        let powershell = vectors.iter().any(|v| {
            v.input.runner_path.as_deref() == Some("powershell")
                && v.input
                    .command
                    .as_ref()
                    .is_some_and(|c| c.to_string().contains(flag))
                && v.output.contains("<redacted>")
        });
        assert!(plain, "no plain vector redacts {flag}");
        assert!(powershell, "no PowerShell vector redacts {flag}");
    }
}

#[test]
fn golden_redaction_replays_every_vector() {
    let vectors = load_vectors();
    for (name, _) in REPEATED_FLAG_VECTORS {
        assert!(
            vectors.iter().any(|v| v.name == name),
            "the delta names {name}, which is not in vectors.json"
        );
    }
    for (name, _) in SANITIZER_DELTA_VECTORS {
        assert!(
            vectors.iter().any(|v| v.name == name),
            "the sanitizer delta names {name}, which is not in vectors.json"
        );
    }
    for (name, _) in LINE_BY_LINE_DELTA_VECTORS {
        assert!(
            vectors.iter().any(|v| v.name == name),
            "the line-by-line delta names {name}, which is not in vectors.json"
        );
    }
    for (name, _) in BY_KEY_DELTA_VECTORS {
        assert!(
            vectors.iter().any(|v| v.name == name),
            "the by-key delta names {name}, which is not in vectors.json"
        );
    }
    let mut compared = 0usize;
    let mut failures = Vec::new();
    for vector in vectors.iter() {
        match answer(vector) {
            Ok(got) if got == wanted_output(vector) => compared += 1,
            Ok(got) => failures.push(format!(
                "{}: got {got:?}, the TS answered {:?} (wanted {:?})",
                vector.name,
                vector.output,
                wanted_output(vector)
            )),
            Err(why) => failures.push(why),
        }
    }
    assert!(
        failures.is_empty(),
        "{} vectors differ from the TS golden:\n{}",
        failures.len(),
        failures.join("\n")
    );
    check_floor("golden/redaction", compared, REDACTION_FLOOR).unwrap();
    println!("compared {compared} floor {REDACTION_FLOOR}");
}

#[test]
fn an_empty_or_shrunken_vector_list_fails_the_floor() {
    assert!(check_floor("x", 0, REDACTION_FLOOR).is_err());
    assert!(check_floor("x", REDACTION_FLOOR - 1, REDACTION_FLOOR).is_err());
    assert!(check_floor("x", REDACTION_FLOOR, REDACTION_FLOOR).is_ok());
}

/// The `redact` vectors the `powershell-verbatim-literals` delta rewrites (pinned: a different count means the
/// oracle's rules or the recordings moved; editing a vector to the new shape lowers it).
const VERBATIM_VECTORS: usize = 15;
/// The argv elements those vectors rewrite.
const VERBATIM_ARGV_ELEMENTS: usize = 29;

#[test]
fn the_powershell_delta_rewrites_the_recorded_vectors() {
    let (mut vectors, mut elements, mut lines) = (0usize, 0usize, 0usize);
    for vector in load_vectors().iter().filter(|v| v.kind == "redact") {
        let recorded = recorded_argv(vector).expect("a redact vector has an argv");
        let changed = recorded
            .iter()
            .filter(|text| ps_oracle::verbatim_recorded(text, false) != **text)
            .count();
        let line = ps_oracle::verbatim_recorded(&vector.output, true) != vector.output;
        elements += changed;
        lines += usize::from(line);
        vectors += usize::from(changed > 0 || line);
        // No rewritten string still holds the recorded opening.
        for text in recorded
            .iter()
            .map(|t| ps_oracle::verbatim_recorded(t, false))
            .chain([ps_oracle::verbatim_recorded(&vector.output, true)])
        {
            assert!(
                !text.contains("\"`\""),
                "{}: still holds the recorded wrapper: {text}",
                vector.name
            );
        }
    }
    assert_eq!(vectors, VERBATIM_VECTORS, "vectors changed");
    assert_eq!(elements, VERBATIM_ARGV_ELEMENTS, "argv elements changed");
    assert_eq!(lines, VERBATIM_VECTORS, "recorded lines changed");
}

#[test]
fn deltas_json_names_the_powershell_delta_with_a_reason() {
    let path = redaction_dir().join("deltas.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let deltas: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let reason = deltas["powershell-verbatim-literals"]
        .as_str()
        .unwrap_or_default();
    assert!(reason.len() > 20, "the delta has no reason");
}

#[test]
fn the_redaction_deltas_file_records_the_decisions() {
    let path = redaction_dir().join("deltas.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let deltas: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let mut keys: Vec<&str> = deltas
        .as_object()
        .expect("deltas.json is an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    // The sibling delta `powershell-verbatim-literals` (quick 261129-21p) is checked above, and
    // `powershell-value-spans-a-line-terminator` (quick 261204-7jf) and
    // `auth-sanitizers-redact-at-any-depth-and-add-no-key` (quick 261204-l6v) and
    // `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value` (quick 261204-nne) and
    // `auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses` (quick 261205-8rk) and
    // `epic-save-path-redacted` (quick 261229-c3i) below.
    assert_eq!(
        keys,
        vec![
            BY_KEY_DELTA,
            LINE_BY_LINE_DELTA,
            SANITIZER_DELTA,
            COMET_ACCOUNT_DELTA,
            SAVE_PATH_DELTA,
            LINE_TERMINATOR_DELTA,
            "powershell-verbatim-literals",
            REDACTION_DELTA
        ],
        "deltas.json keys"
    );
    let reason = deltas[REDACTION_DELTA].as_str().unwrap_or_default();
    assert!(reason.starts_with("quick 261129-21u:"), "{reason}");
    for (name, _) in REPEATED_FLAG_VECTORS {
        assert!(reason.contains(name), "the reason names {name}");
    }
    for phrase in ["<flag>=<redacted>", "NAME=<redacted>", "261127-u6h"] {
        assert!(reason.contains(phrase), "the reason holds {phrase}");
    }
    assert!(
        !reason.contains("<HOME>"),
        "the reason names no home placeholder"
    );
}

#[test]
fn the_comet_account_delta_is_recorded_and_no_recorded_vector_holds_a_flag() {
    let path = redaction_dir().join("deltas.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let deltas: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let reason = deltas[COMET_ACCOUNT_DELTA].as_str().unwrap_or_default();
    assert!(reason.starts_with("quick 261227-hqf:"), "{reason}");
    for flag in COMET_ACCOUNT_FLAGS {
        assert!(reason.contains(flag), "the reason names {flag}");
    }
    assert!(
        !reason.contains("<HOME>"),
        "the reason names no home placeholder"
    );
    // The delta changes no comparison only while no recorded redact vector holds either flag.
    let (mut scanned, mut holding) = (0usize, Vec::new());
    for vector in load_vectors().iter().filter(|v| v.kind == "redact") {
        scanned += 1;
        let recorded = recorded_argv(vector).expect("a redact vector has an argv");
        if recorded
            .iter()
            .chain([&vector.output])
            .any(|text| COMET_ACCOUNT_FLAGS.iter().any(|flag| text.contains(flag)))
        {
            holding.push(vector.name.clone());
        }
    }
    assert!(
        scanned >= REDACT_VECTORS,
        "scanned {scanned} redact vectors, below {REDACT_VECTORS}"
    );
    assert!(
        holding.is_empty(),
        "these vectors hold an account flag, so the delta changes them: {holding:?}"
    );
}

/// The `redact` vectors in `vectors.json`: the scan below must see at least this many, so an empty scan cannot pass.
const REDACT_VECTORS: usize = 54;

#[test]
fn the_save_path_delta_is_recorded_and_no_recorded_vector_holds_the_flag() {
    let path = redaction_dir().join("deltas.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let deltas: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let reason = deltas[SAVE_PATH_DELTA].as_str().unwrap_or_default();
    assert!(reason.starts_with("quick 261229-c3i:"), "{reason}");
    assert!(reason.contains(SAVE_PATH_FLAG), "the reason names the flag");
    assert!(
        !reason.contains("<HOME>"),
        "the reason names no home placeholder"
    );
    // The delta changes no comparison only while no recorded redact vector holds the flag.
    let (mut scanned, mut holding) = (0usize, Vec::new());
    for vector in load_vectors().iter().filter(|v| v.kind == "redact") {
        scanned += 1;
        let recorded = recorded_argv(vector).expect("a redact vector has an argv");
        if recorded
            .iter()
            .chain([&vector.output])
            .any(|text| text.contains(SAVE_PATH_FLAG))
        {
            holding.push(vector.name.clone());
        }
    }
    assert!(
        scanned >= REDACT_VECTORS,
        "scanned {scanned} redact vectors, below {REDACT_VECTORS}"
    );
    assert!(
        holding.is_empty(),
        "these vectors hold the save path flag, so the delta changes them: {holding:?}"
    );
}

#[test]
fn the_line_terminator_delta_is_recorded_and_no_recorded_vector_holds_one() {
    let path = redaction_dir().join("deltas.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let deltas: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let reason = deltas[LINE_TERMINATOR_DELTA].as_str().unwrap_or_default();
    assert!(reason.starts_with("quick 261204-7jf:"), "{reason}");
    for phrase in [REDACTION_DELTA, "up to its closing text"] {
        assert!(reason.contains(phrase), "the reason holds {phrase}");
    }
    assert!(
        !reason.contains("<HOME>"),
        "the reason names no home placeholder"
    );
    // The delta changes no comparison only while no recorded redact vector holds a line terminator.
    let terminators: &[char] = &['\n', '\r', '\u{2028}', '\u{2029}'];
    let (mut scanned, mut holding) = (0usize, Vec::new());
    for vector in load_vectors().iter().filter(|v| v.kind == "redact") {
        scanned += 1;
        let recorded = recorded_argv(vector).expect("a redact vector has an argv");
        if recorded
            .iter()
            .chain([&vector.output])
            .any(|text| text.contains(terminators))
        {
            holding.push(vector.name.clone());
        }
    }
    assert!(
        scanned >= REDACT_VECTORS,
        "scanned {scanned} redact vectors, below {REDACT_VECTORS}"
    );
    assert!(
        holding.is_empty(),
        "these vectors hold a line terminator, so the delta changes them: {holding:?}"
    );
}

/// The `sanitize-*` vectors in `vectors.json` (17 gog, 17 nile): the scan below must see at least this many.
const SANITIZE_VECTORS: usize = 34;

#[test]
fn the_sanitizer_delta_is_recorded_and_changes_exactly_the_pinned_vectors() {
    let path = redaction_dir().join("deltas.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let deltas: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let reason = deltas[SANITIZER_DELTA].as_str().unwrap_or_default();
    assert!(reason.starts_with("quick 261204-l6v:"), "{reason}");
    for phrase in ["any depth", "18 of the 34"] {
        assert!(reason.contains(phrase), "the reason holds {phrase}");
    }
    assert!(
        !reason.contains("<HOME>"),
        "the reason names no home placeholder"
    );
    let vectors = load_vectors();
    let mut names = std::collections::BTreeSet::new();
    for (name, answered) in SANITIZER_DELTA_VECTORS {
        assert!(names.insert(name), "{name} is listed twice");
        let suffix = name
            .strip_prefix("sanitize-gog-")
            .or_else(|| name.strip_prefix("sanitize-nile-"))
            .unwrap_or_else(|| panic!("{name} is not a gog or nile sanitize vector"));
        assert!(reason.contains(suffix), "the reason names {suffix}");
        let vector = vectors
            .iter()
            .find(|v| v.name == name)
            .unwrap_or_else(|| panic!("{name} is not in vectors.json"));
        assert!(
            vector.kind.starts_with("sanitize-"),
            "{name} is a {} vector",
            vector.kind
        );
        assert_ne!(
            answered, vector.output,
            "{name}: the delta's answer is the recorded one"
        );
        assert!(
            !answered.contains("synth"),
            "{name}: the answer holds synth"
        );
    }
    let (mut scanned, mut unchanged) = (0usize, 0usize);
    for vector in vectors.iter().filter(|v| v.kind.starts_with("sanitize-")) {
        scanned += 1;
        let later = LINE_BY_LINE_DELTA_VECTORS
            .iter()
            .chain(BY_KEY_DELTA_VECTORS.iter())
            .any(|(name, _)| *name == vector.name);
        unchanged += usize::from(!names.contains(vector.name.as_str()) && !later);
    }
    assert!(
        scanned >= SANITIZE_VECTORS,
        "scanned {scanned} sanitize vectors, below {SANITIZE_VECTORS}"
    );
    assert_eq!(unchanged, 12, "sanitize vectors compared as recorded");
}

#[test]
fn the_line_by_line_delta_is_recorded_and_changes_exactly_the_split_vectors() {
    let path = redaction_dir().join("deltas.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let deltas: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let reason = deltas[LINE_BY_LINE_DELTA].as_str().unwrap_or_default();
    assert!(reason.starts_with("quick 261204-nne:"), "{reason}");
    for phrase in [
        "line by line",
        "2 of the 34",
        SANITIZER_DELTA,
        "2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came",
    ] {
        assert!(reason.contains(phrase), "the reason holds {phrase}");
    }
    assert!(
        !reason.contains("<HOME>"),
        "the reason names no home placeholder"
    );
    let vectors = load_vectors();
    let mut names = std::collections::BTreeSet::new();
    for (name, answered) in LINE_BY_LINE_DELTA_VECTORS {
        assert!(names.insert(name), "{name} is listed twice");
        assert!(
            !SANITIZER_DELTA_VECTORS.iter().any(|(n, _)| *n == name),
            "{name} is also in SANITIZER_DELTA_VECTORS"
        );
        let vector = vectors
            .iter()
            .find(|v| v.name == name)
            .unwrap_or_else(|| panic!("{name} is not in vectors.json"));
        assert!(
            vector.kind.starts_with("sanitize-"),
            "{name} is a {} vector",
            vector.kind
        );
        let suffix = name
            .strip_prefix("sanitize-gog-")
            .or_else(|| name.strip_prefix("sanitize-nile-"))
            .unwrap_or_else(|| panic!("{name} is not a gog or nile sanitize vector"));
        assert!(reason.contains(suffix), "the reason names {suffix}");
        let line = vector
            .input
            .line
            .as_deref()
            .expect("a sanitize vector has a line");
        // The TS handed it back, because it is not one JSON value.
        assert_eq!(vector.output, line, "{name}: the TS did not hand it back");
        assert!(
            serde_json::from_str::<Value>(line).is_err(),
            "{name}: the input parses as one value"
        );
        assert_ne!(
            answered, vector.output,
            "{name}: the delta's answer is the recorded one"
        );
        assert!(
            !answered.contains("synth"),
            "{name}: the answer holds synth"
        );
        assert_eq!(
            answered.matches('\n').count(),
            line.matches('\n').count(),
            "{name}: the answer's LF count"
        );
    }
    // The set the rule changes, computed from the inputs alone: a sanitize vector that is not one JSON value
    // and has at least one line that is one object or array.
    let (mut scanned, mut computed) = (0usize, std::collections::BTreeSet::new());
    for vector in vectors.iter().filter(|v| v.kind.starts_with("sanitize-")) {
        scanned += 1;
        let line = vector
            .input
            .line
            .as_deref()
            .expect("a sanitize vector has a line");
        let split = serde_json::from_str::<Value>(line).is_err()
            && line.split_inclusive('\n').any(|l| {
                matches!(
                    serde_json::from_str::<Value>(l),
                    Ok(Value::Object(_) | Value::Array(_))
                )
            });
        if split {
            computed.insert(vector.name.as_str());
        }
    }
    assert!(
        scanned >= SANITIZE_VECTORS,
        "scanned {scanned} sanitize vectors, below {SANITIZE_VECTORS}"
    );
    assert_eq!(computed, names, "the vectors the line-by-line rule changes");
}

/// Whether `line` parses, with serde_json, as one object or array.
fn oracle_is_container(line: &str) -> bool {
    matches!(
        serde_json::from_str::<Value>(line),
        Ok(Value::Object(_) | Value::Array(_))
    )
}

#[test]
fn the_by_key_delta_is_recorded_and_changes_exactly_the_truncated_vectors() {
    let path = redaction_dir().join("deltas.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let deltas: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let reason = deltas[BY_KEY_DELTA].as_str().unwrap_or_default();
    assert!(reason.starts_with("quick 261205-8rk:"), "{reason}");
    for phrase in [
        "by key",
        "last LF",
        "2 of the 34",
        LINE_BY_LINE_DELTA,
        "2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines",
    ] {
        assert!(reason.contains(phrase), "the reason holds {phrase}");
    }
    assert!(
        !reason.contains("<HOME>"),
        "the reason names no home placeholder"
    );
    let vectors = load_vectors();
    let mut names = std::collections::BTreeSet::new();
    for (name, answered) in BY_KEY_DELTA_VECTORS {
        assert!(names.insert(name), "{name} is listed twice");
        assert!(
            !SANITIZER_DELTA_VECTORS.iter().any(|(n, _)| *n == name),
            "{name} is also in SANITIZER_DELTA_VECTORS"
        );
        assert!(
            !LINE_BY_LINE_DELTA_VECTORS.iter().any(|(n, _)| *n == name),
            "{name} is also in LINE_BY_LINE_DELTA_VECTORS"
        );
        let vector = vectors
            .iter()
            .find(|v| v.name == name)
            .unwrap_or_else(|| panic!("{name} is not in vectors.json"));
        assert!(
            vector.kind.starts_with("sanitize-"),
            "{name} is a {} vector",
            vector.kind
        );
        let suffix = name
            .strip_prefix("sanitize-gog-")
            .or_else(|| name.strip_prefix("sanitize-nile-"))
            .unwrap_or_else(|| panic!("{name} is not a gog or nile sanitize vector"));
        assert!(reason.contains(suffix), "the reason names {suffix}");
        let line = vector
            .input
            .line
            .as_deref()
            .expect("a sanitize vector has a line");
        // The TS handed it back, and no part of it parses as one object or array.
        assert_eq!(vector.output, line, "{name}: the TS did not hand it back");
        assert!(
            !oracle_is_container(line),
            "{name}: the input parses as one object or array"
        );
        assert!(
            !line.split_inclusive('\n').any(oracle_is_container),
            "{name}: a line of the input parses as one object or array"
        );
        assert_ne!(
            answered, vector.output,
            "{name}: the delta's answer is the recorded one"
        );
        assert!(!answered.contains("synt"), "{name}: the answer holds synt");
        assert_eq!(
            answered.matches('\n').count(),
            line.matches('\n').count(),
            "{name}: the answer's LF count"
        );
    }
    // The set the rule changes, computed from the inputs alone: a sanitize vector that does not parse whole,
    // has no line that is one object or array, and holds a member of one of its kind's token keys.
    let (mut scanned, mut computed) = (0usize, std::collections::BTreeSet::new());
    for vector in vectors.iter().filter(|v| v.kind.starts_with("sanitize-")) {
        scanned += 1;
        let keys: &[&str] = match vector.kind.as_str() {
            "sanitize-gog" => &ORACLE_GOG_KEYS,
            "sanitize-nile" => &ORACLE_NILE_KEYS,
            other => panic!("{}: unknown sanitize kind {other}", vector.name),
        };
        let line = vector
            .input
            .line
            .as_deref()
            .expect("a sanitize vector has a line");
        let by_key = serde_json::from_str::<Value>(line).is_err()
            && !line.split_inclusive('\n').any(oracle_is_container)
            && !oracle_key_members(line, keys).is_empty();
        if by_key {
            computed.insert(vector.name.as_str());
        }
    }
    assert!(
        scanned >= SANITIZE_VECTORS,
        "scanned {scanned} sanitize vectors, below {SANITIZE_VECTORS}"
    );
    assert_eq!(computed, names, "the vectors the by-key rule changes");
}

/// gog's token keys, as a test-side literal (never `LogSanitizer::keys()`).
const ORACLE_GOG_KEYS: [&str; 4] = ["access_token", "session_id", "refresh_token", "user_id"];
/// nile's token keys, as a test-side literal (never `LogSanitizer::keys()`).
const ORACLE_NILE_KEYS: [&str; 4] = ["url", "code_verifier", "serial", "client_id"];

/// The byte index just after the colon of each member of a token key in `line`: the key written as `"key"`,
/// then optional JSON whitespace, then `:`. Text only, with std only, sharing no code with the product.
fn oracle_key_members(line: &str, keys: &[&str]) -> Vec<usize> {
    let mut out = Vec::new();
    for key in keys {
        let quoted = format!("\"{key}\"");
        for (at, _) in line.match_indices(&quoted) {
            let rest = &line[at + quoted.len()..];
            let after_space = rest.trim_start_matches([' ', '\t', '\r', '\n']);
            if after_space.starts_with(':') {
                out.push(line.len() - after_space.len() + 1);
            }
        }
    }
    out.sort_unstable();
    out
}

/// The token keys in `value` at any depth: an object member whose key is a token key counts once, and its
/// value is not entered.
fn oracle_token_keys(value: &Value, keys: &[&str]) -> usize {
    match value {
        Value::Object(map) => map
            .iter()
            .map(|(key, member)| {
                if keys.contains(&key.as_str()) {
                    1
                } else {
                    oracle_token_keys(member, keys)
                }
            })
            .sum(),
        Value::Array(items) => items.iter().map(|item| oracle_token_keys(item, keys)).sum(),
        _ => 0,
    }
}

/// Every key path in `value` (object keys and array indices joined from the root). With `skip`, the value
/// of a token-keyed member is not entered.
fn oracle_key_paths(value: &Value, skip: &[&str], at: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, member) in map {
                let path = format!("{at}/{key}");
                out.push(path.clone());
                if !skip.contains(&key.as_str()) {
                    oracle_key_paths(member, skip, &path, out);
                }
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                let path = format!("{at}/{index}");
                out.push(path.clone());
                oracle_key_paths(item, skip, &path, out);
            }
        }
        _ => {}
    }
}

/// Checks (a)-(d) of the oracle on one answer `text` to an `input` that is one object or array.
fn oracle_check_answer(name: &str, which: &str, input: &Value, keys: &[&str], text: &str) {
    let wanted_count = oracle_token_keys(input, keys);
    let mut wanted_paths = Vec::new();
    oracle_key_paths(input, keys, "", &mut wanted_paths);
    wanted_paths.sort();
    // (a) one trailing LF, and the text parses.
    assert!(
        text.ends_with('\n') && !text.ends_with("\n\n"),
        "{name} ({which}): not one trailing LF: {text:?}"
    );
    let out: Value =
        serde_json::from_str(text).unwrap_or_else(|e| panic!("{name} ({which}): {e}: {text:?}"));
    // (b) one <redacted> per token key the input holds, at any depth.
    assert_eq!(
        text.matches("<redacted>").count(),
        wanted_count,
        "{name} ({which}): redactions: {text:?}"
    );
    // (c) the same key paths, none added or dropped, and nothing under a token key.
    let mut paths = Vec::new();
    oracle_key_paths(&out, &[], "", &mut paths);
    paths.sort();
    assert_eq!(paths, wanted_paths, "{name} ({which}): key paths");
    // (d) no synthetic token survives.
    assert!(
        !text.contains("synth"),
        "{name} ({which}): holds synth: {text:?}"
    );
}

#[test]
fn every_sanitize_answer_redacts_exactly_the_token_keys_its_input_holds() {
    let (mut parsed, mut handed_back) = (BTreeMap::<&str, usize>::new(), 0usize);
    let (mut line_by_line, mut lines_answered, mut by_key) = (0usize, 0usize, 0usize);
    let vectors = load_vectors();
    for vector in vectors.iter().filter(|v| v.kind.starts_with("sanitize-")) {
        let keys: &[&str] = match vector.kind.as_str() {
            "sanitize-gog" => &ORACLE_GOG_KEYS,
            "sanitize-nile" => &ORACLE_NILE_KEYS,
            other => panic!("{}: unknown sanitize kind {other}", vector.name),
        };
        let line = vector
            .input
            .line
            .as_deref()
            .expect("a sanitize vector has a line");
        let name = vector.name.as_str();
        // The replay's expectation and what the product answers: both must hold the oracle's rule.
        let candidates = [
            ("wanted", wanted_output(vector)),
            (
                "answered",
                answer(vector).expect("a sanitize vector answers"),
            ),
        ];
        match serde_json::from_str::<Value>(line) {
            Ok(input @ (Value::Object(_) | Value::Array(_))) => {
                *parsed.entry(vector.kind.as_str()).or_default() += 1;
                for (which, text) in &candidates {
                    oracle_check_answer(name, which, &input, keys, text);
                }
            }
            // A whole-line primitive: it comes back byte for byte.
            Ok(_) => {
                handed_back += 1;
                for (which, text) in &candidates {
                    assert_eq!(text, line, "{name} ({which}): not handed back");
                }
            }
            // Not one JSON value: each line is answered alone. A line that is one object or array holds the
            // oracle's rule; a line with a token-key member is answered by key; every other line comes back
            // byte for byte.
            Err(_) => {
                let input_lines: Vec<&str> = line.split_inclusive('\n').collect();
                let parsed_lines = input_lines
                    .iter()
                    .filter(|l| oracle_is_container(l))
                    .count();
                let by_key_lines = input_lines
                    .iter()
                    .filter(|l| !oracle_is_container(l) && !oracle_key_members(l, keys).is_empty())
                    .count();
                for (which, text) in &candidates {
                    let text_lines: Vec<&str> = text.split_inclusive('\n').collect();
                    assert_eq!(
                        text_lines.len(),
                        input_lines.len(),
                        "{name} ({which}): line count: {text:?}"
                    );
                    for (input_line, text_line) in input_lines.iter().zip(&text_lines) {
                        let members = oracle_key_members(input_line, keys);
                        match serde_json::from_str::<Value>(input_line) {
                            Ok(input @ (Value::Object(_) | Value::Array(_))) => {
                                oracle_check_answer(name, which, &input, keys, text_line);
                            }
                            _ if !members.is_empty() => {
                                assert_ne!(
                                    text_line, input_line,
                                    "{name} ({which}): a by-key line handed back"
                                );
                                assert_eq!(
                                    text_line.matches("<redacted>").count(),
                                    members.len(),
                                    "{name} ({which}): by-key redactions: {text_line:?}"
                                );
                                assert!(
                                    text_line.starts_with(&input_line[..members[0]]),
                                    "{name} ({which}): a by-key line's head changed: {text_line:?}"
                                );
                                assert!(
                                    !text_line.contains("synt"),
                                    "{name} ({which}): holds synt: {text_line:?}"
                                );
                            }
                            _ => assert_eq!(
                                text_line, input_line,
                                "{name} ({which}): a line not handed back"
                            ),
                        }
                    }
                    if parsed_lines == 0 && by_key_lines == 0 {
                        assert_eq!(text, line, "{name} ({which}): not handed back");
                    }
                }
                if parsed_lines > 0 {
                    line_by_line += 1;
                    lines_answered += parsed_lines;
                } else if by_key_lines > 0 {
                    by_key += 1;
                } else {
                    handed_back += 1;
                }
            }
        }
    }
    assert_eq!(parsed.get("sanitize-gog"), Some(&12), "gog vectors parsed");
    assert_eq!(
        parsed.get("sanitize-nile"),
        Some(&12),
        "nile vectors parsed"
    );
    assert_eq!(line_by_line, 2, "vectors answered line by line");
    assert_eq!(lines_answered, 4, "lines answered line by line");
    assert_eq!(by_key, 2, "vectors answered by key");
    assert_eq!(handed_back, 6, "vectors handed back");
}
