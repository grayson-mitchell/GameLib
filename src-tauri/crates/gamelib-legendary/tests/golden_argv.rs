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

use gamelib_legendary::command::{LegendaryCommand, ParamValue};
use gamelib_legendary::testing::{
    golden_case_input_in_order, golden_cases, golden_dir, manifest_of,
};
use serde_json::{json, Value};

/// The count of cases this file replays; the committed `MANIFEST.json` must equal it.
const ARGV_FLOOR: usize = 93;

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
        // list, status, cleanup, auth, egl-sync and `download`, which the TS builder has no `case` for.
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
    json: Value,
    input: Input,
}

fn load(name: &str, json: &Value) -> Case {
    Case {
        json: json.clone(),
        input: golden_case_input_in_order("argv", name),
    }
}

/// Replays one case. `Ok` when the Rust builder answers what the TS recorded.
fn replay(case: &Case) -> Result<(), String> {
    let command = command_from(&case.input)?;
    let built = command.to_argv();
    if let Some(threw) = case.json.get("threw") {
        let error = built.err().ok_or("the TS threw, the Rust built an argv")?;
        let got = format!("Error: {}", error.message());
        return if threw == &json!(got) {
            Ok(())
        } else {
            Err(format!("threw {got:?}, want {threw}"))
        };
    }
    let want = strings(&case.json["argv"])?;
    let got =
        built.map_err(|e| format!("the Rust threw {:?}, the TS built {want:?}", e.message()))?;
    if got == want {
        Ok(())
    } else {
        Err(format!("argv {got:?}, want {want:?}"))
    }
}

#[test]
fn golden_argv_replays_every_recorded_case() {
    let cases = golden_cases("argv");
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
        "both unterminated-quote cases are replayed as errors"
    );
    println!("golden argv: compared {} floor {ARGV_FLOOR}", cases.len());
}

/// 82 D-05: the comparison is proved able to fail, by planting one mismatch in a copy of a case.
#[test]
fn a_planted_mismatch_in_a_copy_of_a_case_fails_the_replay() {
    let cases = golden_cases("argv");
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
}
