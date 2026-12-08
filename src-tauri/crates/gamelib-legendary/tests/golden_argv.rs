//! The Rust replay of `golden/argv` (91-06 recorded 93 cases from `LegendaryLibraryManager.commandToArgsArray`):
//! the subcommand and its positional words, the parameters in the order the TS object held them (a bare flag
//! for `true`, nothing for false, empty and zero, numbers as JS number text), `install`'s `--install-tag=` and
//! repeated `--install-tag`, `launch`'s `extraArguments` through the npm-faithful lexer and `gameArguments`
//! after `--`.
//!
//! A case input is the TS object as JSON, so its entries map straight onto `LegendaryCommand`: `subcommand`
//! picks the constructor (and so the positional order the TS `switch` uses), every `-`-prefixed entry is a
//! parameter in file order (read with `golden_case_input_in_order`, because a `serde_json::Value` object sorts
//! its keys), and `sdlList`, `extraArguments` and `gameArguments` ride along. Any other key (`appName` on
//! `status`, say) is ignored by the builder, as it was by the TS. A case with `threw` is the lexer's error text
//! (`Error: <message>`).
//!
//! The count floor below equals the cases on disk and the committed manifest, so editing the JSON alone
//! cannot lower the bar, and each comparison is proved able to fail by editing a copy of a case. The quirks
//! the recorded cases pin are filed as todos and named in `command.rs`.
//!
//! 91.1-13 fixed the quirks in Rust, so the TS-recorded goldens are NOT edited (D-15 as amended): each fix is a
//! named key of `golden/argv/deltas.json` and a row of [`FIXES`], which says what the golden recorded (checked, so
//! the premise cannot drift) and what Rust answers instead for exactly the cases the fix touches. Every other case
//! is compared to the TS golden as before.

use gamelib_legendary::command::{ArgvRefusal, LegendaryCommand, ParamValue};
use gamelib_legendary::testing::{
    golden_case_input_in_order, golden_cases, golden_dir, manifest_of,
};
use serde_json::{json, Value};

/// The count of cases this file replays; the committed `MANIFEST.json` must equal it.
const ARGV_FLOOR: usize = 93;

/// What a builder answers: an argv, or (the TS threw an `Error`, Rust refuses) a message.
enum Answer {
    Argv(&'static [&'static str]),
    /// The TS `Error: <message>` as recorded in `threw`, or the fixed text of Rust's refusal.
    Message(&'static str),
}

/// One fix: the `deltas.json` key that names it, the case it changes, what the TS golden recorded and what
/// Rust answers instead.
struct Fix {
    delta: &'static str,
    case: &'static str,
    ts: Answer,
    rust: Answer,
}

const FIXES: &[Fix] = &[
    Fix {
        delta: "legendary-argv-unterminated-quote-in-launch-options-throws",
        case: "argv--launch-extra-unterminated-double-quote",
        ts: Answer::Message("Got EOF while in a quoted string"),
        rust: Answer::Message("The launch options have an unterminated quote"),
    },
    Fix {
        delta: "legendary-argv-unterminated-quote-in-launch-options-throws",
        case: "argv--launch-extra-unterminated-single-quote",
        ts: Answer::Message("Got EOF while in a quoted string"),
        rust: Answer::Message("The launch options have an unterminated quote"),
    },
    Fix {
        delta: "legendary-argv-download-subcommand-has-no-positional",
        case: "argv--download-has-no-positional",
        ts: Answer::Argv(&["download", "-y"]),
        rust: Answer::Argv(&["download", "Fortnite", "-y"]),
    },
    Fix {
        delta: "legendary-argv-empty-sdl-list-emits-a-bare-install-tag",
        case: "argv--install-empty-sdl-list",
        ts: Answer::Argv(&[
            "install",
            "Fortnite",
            "--install-tag=",
            "--platform",
            "Windows",
            "--base-path",
            "<HOME>/Games",
            "--skip-dlcs",
            "-y",
        ]),
        rust: Answer::Argv(&[
            "install",
            "Fortnite",
            "--platform",
            "Windows",
            "--base-path",
            "<HOME>/Games",
            "--skip-dlcs",
            "-y",
        ]),
    },
    Fix {
        delta: "legendary-argv-falsy-parameter-values-are-dropped",
        case: "argv--semantics-empty-string-and-zero-skipped",
        ts: Answer::Argv(&["launch", "Fortnite"]),
        rust: Answer::Argv(&["launch", "Fortnite", "--language", "", "--max-workers", "0"]),
    },
];

/// Every case of the slice (`deltas.json` is the list of differences, not a case).
fn argv_cases() -> Vec<(String, Value)> {
    golden_cases("argv")
        .into_iter()
        .filter(|(name, _)| name.starts_with("argv--"))
        .collect()
}

/// A case input as the TS object held it: its entries in file order.
type Input = Vec<(String, Value)>;

fn entry<'a>(input: &'a Input, key: &str) -> Option<&'a Value> {
    input.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn text<'a>(input: &'a Input, key: &str) -> Result<&'a str, String> {
    entry(input, key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("the input has no text {key}"))
}

fn strings(value: &Value) -> Result<Vec<String>, String> {
    value
        .as_array()
        .ok_or("not an array")?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_string)
                .ok_or_else(|| "not a string".to_string())
        })
        .collect()
}

/// The command a case input describes.
fn command_from(input: &Input) -> Result<LegendaryCommand, String> {
    let mut command = match entry(input, "subcommand").and_then(Value::as_str) {
        None => LegendaryCommand::without_subcommand(),
        Some("install") => LegendaryCommand::install(text(input, "appName")?),
        Some("download") => LegendaryCommand::download(text(input, "appName")?),
        Some("launch") => LegendaryCommand::launch(text(input, "appName")?),
        Some("update") => LegendaryCommand::update(text(input, "appName")?),
        Some("info") => LegendaryCommand::info(text(input, "appName")?),
        Some("sync-saves") => LegendaryCommand::sync_saves(text(input, "appName")?),
        Some("uninstall") => LegendaryCommand::uninstall(text(input, "appName")?),
        Some("repair") => LegendaryCommand::repair(text(input, "appName")?),
        Some("move") => {
            LegendaryCommand::move_game(text(input, "appName")?, text(input, "newBasePath")?)
        }
        Some("eos-overlay") => LegendaryCommand::eos_overlay(text(input, "action")?),
        Some("import") => LegendaryCommand::import(
            text(input, "appName")?,
            text(input, "installationDirectory")?,
        ),
        // list, status, cleanup, auth and egl-sync, which take no positional word.
        Some(other) => LegendaryCommand::plain(other),
    };
    if let Some(tags) = entry(input, "sdlList") {
        command = command.with_sdl_list(strings(tags)?);
    }
    if let Some(extra) = entry(input, "extraArguments").and_then(Value::as_str) {
        command = command.with_extra_arguments(extra);
    }
    if let Some(args) = entry(input, "gameArguments") {
        command = command.with_game_arguments(strings(args)?);
    }
    for (key, value) in input {
        if !key.starts_with('-') {
            continue;
        }
        let value = match value {
            Value::Bool(b) => ParamValue::Flag(*b),
            Value::String(s) => ParamValue::Text(s.clone()),
            Value::Number(n) => ParamValue::Number(n.as_f64().ok_or("number is not an f64")?),
            other => return Err(format!("{key}: a {other} is not a parameter value")),
        };
        command = command.param(key, value);
    }
    Ok(command)
}

/// A case file: its JSON (without ordered keys) and its `input` entries in file order.
#[derive(Clone)]
struct Case {
    name: String,
    json: Value,
    input: Input,
}

fn load(name: &str, json: &Value) -> Case {
    Case {
        name: name.to_string(),
        json: json.clone(),
        input: golden_case_input_in_order("argv", name),
    }
}

/// What the Rust builder answers, as an [`Answer`]-shaped value to compare: the argv, or the refusal's text.
fn rust_answer(command: &LegendaryCommand) -> Result<Vec<String>, String> {
    command
        .to_argv()
        .map_err(|refusal: ArgvRefusal| refusal.message().to_string())
}

fn words(answer: &Answer) -> Vec<String> {
    match answer {
        Answer::Argv(argv) => argv.iter().map(|w| w.to_string()).collect(),
        Answer::Message(_) => panic!("not an argv"),
    }
}

/// Replays a case a fix touches: the golden must still say what the table says the TS did, and Rust answers
/// what the table says the fix makes it answer.
fn replay_fixed(case: &Case, fix: &Fix, built: Result<Vec<String>, String>) -> Result<(), String> {
    match &fix.ts {
        Answer::Message(message) => {
            let want = json!(format!("Error: {message}"));
            if case.json.get("threw") != Some(&want) {
                return Err(format!("the golden no longer records the throw {want}"));
            }
        }
        Answer::Argv(_) => {
            if strings(&case.json["argv"])? != words(&fix.ts) {
                return Err("the golden no longer records the TS argv".to_string());
            }
        }
    }
    match (&fix.rust, built) {
        (Answer::Message(want), Err(got)) if got == *want => Ok(()),
        (Answer::Argv(_), Ok(got)) if got == words(&fix.rust) => Ok(()),
        (_, got) => Err(format!("{} answered {got:?} instead of the fix", fix.delta)),
    }
}

/// Replays one case. `Ok` when the Rust builder answers what the TS recorded, or what the fix named for the case
/// in `deltas.json` says it answers instead.
fn replay(case: &Case) -> Result<(), String> {
    let command = command_from(&case.input)?;
    let built = rust_answer(&command);
    if let Some(fix) = FIXES.iter().find(|fix| fix.case == case.name) {
        return replay_fixed(case, fix, built);
    }
    if let Some(threw) = case.json.get("threw") {
        let error = built.err().ok_or("the TS threw, the Rust built an argv")?;
        let got = format!("Error: {error}");
        return if threw == &json!(got) {
            Ok(())
        } else {
            Err(format!("threw {got:?}, want {threw}"))
        };
    }
    let want = strings(&case.json["argv"])?;
    let got = built.map_err(|e| format!("the Rust refused {e:?}, the TS built {want:?}"))?;
    if got == want {
        Ok(())
    } else {
        Err(format!("argv {got:?}, want {want:?}"))
    }
}

#[test]
fn golden_argv_replays_every_recorded_case() {
    let cases = argv_cases();
    let (count, floor) = manifest_of(&golden_dir("argv"));
    assert_eq!(
        cases.len(),
        count,
        "the cases on disk equal the manifest count"
    );
    assert_eq!(
        count, ARGV_FLOOR,
        "the manifest count equals the floor this file carries"
    );
    assert!(
        floor <= count && floor > 0,
        "the manifest floor is positive and within the count"
    );
    let mut threw = 0;
    for (name, json) in &cases {
        replay(&load(name, json)).unwrap_or_else(|e| panic!("{name}: {e}"));
        threw += usize::from(json.get("threw").is_some());
    }
    assert_eq!(
        threw, 2,
        "both unterminated-quote cases are recorded as throws"
    );
    for fix in FIXES {
        assert!(
            cases.iter().any(|(name, _)| name == fix.case),
            "{} is a committed case",
            fix.case
        );
    }
    println!("golden argv: compared {} floor {ARGV_FLOOR}", cases.len());
}

/// 82 D-05: the comparison is proved able to fail, by planting one mismatch in a copy of a case.
#[test]
fn a_planted_mismatch_in_a_copy_of_a_case_fails_the_replay() {
    let cases = argv_cases();
    let find = |name: &str| {
        cases
            .iter()
            .find(|(n, _)| n == name)
            .map(|(n, json)| load(n, json))
            .unwrap_or_else(|| panic!("case {name} is committed"))
    };
    let set_input = |case: &mut Case, key: &str, value: Value| {
        let slot = case
            .input
            .iter_mut()
            .find(|(k, _)| k == key)
            .expect("the input has the key");
        slot.1 = value;
    };

    let case = find("argv--install-sdl-list");
    replay(&case).expect("the unedited case replays");
    let mut edited = case.clone();
    edited.json["argv"][2] = json!("--install-tag");
    assert!(replay(&edited).is_err(), "a changed word");
    let mut edited = case.clone();
    edited.json["argv"].as_array_mut().expect("argv").pop();
    assert!(replay(&edited).is_err(), "a dropped word");
    let mut edited = case.clone();
    set_input(&mut edited, "sdlList", json!(["hd_textures"]));
    assert!(replay(&edited).is_err(), "a changed input");
    // The parameters follow the input's order: swapping two of them must change the argv.
    let mut edited = case.clone();
    edited.input.swap(2, 3);
    assert!(replay(&edited).is_err(), "a swapped parameter order");

    let threw = find("argv--launch-extra-unterminated-double-quote");
    replay(&threw).expect("the unedited threw case replays");
    let mut edited = threw.clone();
    edited.json["threw"] = json!("Error: something else");
    assert!(replay(&edited).is_err(), "a changed error text");
    let mut edited = threw;
    set_input(&mut edited, "extraArguments", json!("-a b"));
    assert!(replay(&edited).is_err(), "an input that no longer throws");

    // A case no fix touches is still compared to the TS golden, throw and all.
    let mut other = find("argv--launch-extra-plain-words");
    replay(&other).expect("the unedited case replays");
    other.json["argv"][2] = json!("-changed");
    assert!(
        replay(&other).is_err(),
        "an unfixed case follows the golden"
    );
}

/// `deltas.json` names exactly the fixes of [`FIXES`], each with prose that cites its todo and says it is a fix.
#[test]
fn deltas_names_exactly_the_fixes_the_replay_applies() {
    let bytes = std::fs::read(golden_dir("argv").join("deltas.json")).unwrap();
    let deltas: Value = serde_json::from_slice(&bytes).unwrap();
    let object = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = object.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut applied: Vec<&str> = FIXES.iter().map(|fix| fix.delta).collect();
    applied.sort_unstable();
    applied.dedup();
    assert_eq!(named, applied, "every delta key has a replay rule and back");
    for (key, prose) in object {
        let prose = prose.as_str().expect("the prose is text");
        assert!(
            prose.contains(key.as_str()),
            "{key}: the prose cites its todo"
        );
        assert!(
            prose.contains("91.1-13"),
            "{key}: the prose says which plan fixed it"
        );
    }
}
