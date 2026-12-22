//! Holds the `golden/app_shell` family to its floor (98.4-02) and replays it against `gamelib_app::app_shell` (98.4-04).
//!
//! The goldens were recorded from the real TypeScript app-shell registration (`src/backend/testUtils/appShellOracle/`, deleted
//! with `appShellFlowRegistration.ts` in 98.4-09): the `frontendReady` handler (its repeating announce and its one-shot boot
//! work, the Snap warning, `--no-gui`, the Windows VC redist probe, the read-only stores notice) and the three replies
//! `getLoginBackground`, `getCurrentChangelog` and `getLatestReleases`. A case holds the facts the run read (`input`), every
//! call the run made in order (`effects`) and what it returned. Texts are recorded as keys, never catalogue wording. This file
//! loads the family and refuses a shrunken one: the case count is held by `APP_SHELL_CASE_FLOOR` here as well as by
//! `MANIFEST.json`, so a family cannot shrink by editing one file, and each group of cases has its own floor so one behaviour
//! cannot be deleted while the total stays up.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use gamelib_app::app_shell::{
    self, ChangelogReadFailure, FrontendReadyFacts, FrontendReadyPorts, InAppDialog,
    LoginBackgroundFiles, VcProbe,
};
use gamelib_app::links::Text;
use gamelib_app::{LogLevel, Platform};
use serde_json::{json, Value};

mod common;

/// The fewest cases the family may hold, so deleting goldens (or lowering the JSON alone) cannot turn the replay vacuous.
const APP_SHELL_CASE_FLOOR: usize = 57;

/// The fewest cases each group of the family holds, by case-name prefix.
const GROUP_FLOORS: [(&str, usize); 7] = [
    ("frontend-ready-", 10),
    ("snap-", 6),
    ("no-gui-", 4),
    ("vc-", 14),
    ("login-background-", 15),
    ("changelog-", 5),
    ("releases-", 3),
];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/app_shell")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Every case of the family in `dir`: its name and its golden, sorted by name.
fn goldens(dir: &Path) -> Vec<(String, Value)> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "MANIFEST.json" && name != "deltas.json")
        .map(|name| name.strip_suffix(".json").unwrap().to_string())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let golden = read_json(&dir.join(format!("{name}.json")));
            (name, golden)
        })
        .collect()
}

/// Why the family in `dir` is below its floors, or `Ok` when it holds them.
fn check_family(dir: &Path) -> Result<(), String> {
    let cases = goldens(dir);
    let manifest = read_json(&dir.join("MANIFEST.json"));
    if cases.len() < APP_SHELL_CASE_FLOOR {
        return Err(format!(
            "{} cases, below the floor of {APP_SHELL_CASE_FLOOR}",
            cases.len()
        ));
    }
    let count = manifest["count"].as_u64().unwrap() as usize;
    if count != cases.len() {
        return Err(format!(
            "MANIFEST count {count} but {} cases on disk",
            cases.len()
        ));
    }
    let floor = manifest["floor"].as_u64().unwrap() as usize;
    if floor < APP_SHELL_CASE_FLOOR {
        return Err(format!(
            "MANIFEST floor {floor} below {APP_SHELL_CASE_FLOOR}"
        ));
    }
    for (prefix, group_floor) in GROUP_FLOORS {
        let held = cases
            .iter()
            .filter(|(name, _)| name.starts_with(prefix))
            .count();
        if held < group_floor {
            return Err(format!("{prefix}: {held} cases, below {group_floor}"));
        }
    }
    for (name, golden) in &cases {
        if golden["case"] != name.as_str() {
            return Err(format!("{name}: the file names another case"));
        }
        for member in ["input", "effects", "returned"] {
            if golden.get(member).is_none() {
                return Err(format!("{name}: no `{member}`"));
            }
        }
    }
    Ok(())
}

/// A copy of the family under a fresh temp directory, for the planted-shrink tests.
fn copy_family(tag: &str) -> PathBuf {
    let copy = std::env::temp_dir().join(format!(
        "gamelib-app-golden-app-shell-{}-{tag}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&copy);
    fs::create_dir_all(&copy).unwrap();
    for entry in fs::read_dir(family_dir()).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), copy.join(entry.file_name())).unwrap();
    }
    copy
}

#[test]
fn the_family_holds_its_floor_of_cases() {
    check_family(&family_dir()).unwrap();
}

#[test]
fn a_planted_family_with_one_case_removed_fails() {
    let copy = copy_family("removed");
    fs::remove_file(copy.join("frontend-ready-first-call.json")).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("below the floor"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

#[test]
fn a_planted_shrink_with_the_manifest_lowered_to_match_fails() {
    let copy = copy_family("lowered");
    fs::remove_file(copy.join("frontend-ready-first-call.json")).unwrap();
    let count = APP_SHELL_CASE_FLOOR - 1;
    fs::write(
        copy.join("MANIFEST.json"),
        format!("{{ \"count\": {count}, \"floor\": {count} }}\n"),
    )
    .unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("below the floor"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

#[test]
fn a_planted_group_shrink_fails() {
    let copy = copy_family("group");
    // Swap one `frontend-ready-` case for a case of another name: the total holds, the group does not.
    let from = copy.join("frontend-ready-repeated-call.json");
    let to = copy.join("zz-extra.json");
    let mut golden = read_json(&from);
    golden["case"] = Value::String("zz-extra".to_string());
    fs::remove_file(&from).unwrap();
    fs::write(&to, golden.to_string()).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("frontend-ready-"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

// ----- the replay ---------------------------------------------------------------------------------------------------------

/// A text as the recorder's `t` fake printed it: the key, the default and the values.
fn token(text: &Text) -> String {
    let params = if text.params.is_empty() {
        Value::Null
    } else {
        Value::Object(
            text.params
                .iter()
                .map(|(name, value)| ((*name).to_string(), json!(value)))
                .collect(),
        )
    };
    format!("[[t {} | {} | {}]]", text.key, text.default, params)
}

/// A scripted answer of a Rust request: `reject` or `throws` fail it.
fn failure(answer: &Value) -> Option<String> {
    ["reject", "throws"]
        .iter()
        .find_map(|member| answer.get(*member))
        .map(|message| message.as_str().unwrap().to_string())
}

/// The case's renderer, config store and PowerShell, scripted from its input. Every call is recorded in the shape the recorder wrote.
struct Script<'a> {
    input: &'a Value,
    effects: RefCell<Vec<Value>>,
}

impl Script<'_> {
    fn record(&self, effect: Value) {
        self.effects.borrow_mut().push(effect);
    }

    /// The probe's stdout: `matching` lines naming the 2022 runtime, then `other` lines naming something else.
    fn stdout(vc: &Value) -> String {
        let matching = vc["matching"].as_u64().unwrap_or(0);
        let other = vc["other"].as_u64().unwrap_or(0);
        let mut lines: Vec<String> = (0..matching)
            .map(|index| format!("Microsoft Visual C++ 2022 Redistributable ({index})"))
            .collect();
        lines.extend((0..other).map(|index| format!("Some Other Product ({index})")));
        lines.join("\n")
    }
}

impl FrontendReadyPorts for Script<'_> {
    fn log(&self, level: LogLevel, message: &str) {
        let level = match level {
            LogLevel::Debug => "debug",
            LogLevel::Info => "info",
            LogLevel::Warning => "warning",
            LogLevel::Error => "error",
        };
        self.record(json!({ "log": { "level": level, "prefix": "Backend", "message": message } }));
    }

    fn warn(&self, parts: &[&str]) {
        self.record(json!({ "consoleWarn": parts }));
    }

    fn mark_frontend_ready(&self) {
        self.record(json!({ "markFrontendReady": true }));
    }

    fn announce_readopted_games(&self) -> Result<(), String> {
        self.record(
            json!({ "rustInvoke": { "channel": "launch_readopted_announce", "args": [] } }),
        );
        self.input
            .get("announce")
            .and_then(failure)
            .map_or(Ok(()), Err)
    }

    fn show_snap_warning(&self) -> bool {
        let value = self.input.get("showSnapWarning").and_then(Value::as_bool);
        self.record(json!({ "kvsGet": ["showSnapWarning", true] }));
        value.unwrap_or(true)
    }

    fn show_dialog(&self, dialog: &InAppDialog) {
        let buttons: Vec<Value> = dialog
            .buttons
            .iter()
            .map(|button| match button.action {
                Some(action) => json!({ "text": token(&button.text), "action": action }),
                None => json!({ "text": token(&button.text) }),
            })
            .collect();
        self.record(json!({ "raiseMainWindow": true }));
        self.record(json!({
            "send": ["showDialog", token(&dialog.title), token(&dialog.message), "MESSAGE", buttons, null],
        }));
        // The shell's dialog helper falls back to a native message box when the renderer cannot take the push.
        if self.input.get("sendThrows").is_some() {
            self.record(json!({
                "log": { "level": "warning", "prefix": "Backend", "message": "showDialogBoxModalAuto: Error: Error" },
            }));
            self.record(json!({
                "messageBox": {
                    "title": token(&dialog.title),
                    "message": token(&dialog.message),
                    "buttons": dialog.buttons.iter().map(|button| token(&button.text)).collect::<Vec<_>>(),
                },
            }));
        }
    }

    fn skip_vc_runtime(&self) -> bool {
        self.record(json!({ "kvsGet": ["skipVcRuntime", false] }));
        self.input
            .get("skipVcRuntime")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    fn start_vc_probe(&self, program: &str, args: &[&str], timeout_ms: u64) {
        self.record(json!({
            "run": { "cmd": program, "argv": args, "opts": { "timeoutMs": timeout_ms, "windowsHide": true } },
        }));
    }

    fn wait_vc_probe(&self) -> Result<VcProbe, String> {
        let vc = &self.input["vc"];
        if vc.get("throws").is_some() {
            // The recorder renders an error as `Error: <class>`.
            return Err("Error: Error".to_string());
        }
        Ok(VcProbe {
            code: match vc.get("code") {
                Some(code) => code.as_i64().map(|code| code as i32),
                None => Some(0),
            },
            stdout: Script::stdout(vc),
            stderr: vc["stderr"].as_str().unwrap_or("").to_string(),
            timed_out: vc["timedOut"].as_bool().unwrap_or(false),
            elapsed_ms: vc["probeMs"].as_u64().unwrap_or(1234),
        })
    }

    fn read_only_notice(&self) -> Result<(), String> {
        self.record(json!({
            "rustInvoke": { "channel": "store_read_only_notice", "args": [{ "tsEntries": [] }] },
        }));
        self.input
            .get("notice")
            .and_then(failure)
            .map_or(Ok(()), Err)
    }
}

/// The login background's file, as the case made it.
struct MadeFile<'a>(Option<&'a str>);

impl LoginBackgroundFiles for MadeFile<'_> {
    fn exists(&self, _path: &str) -> bool {
        matches!(self.0, Some("file" | "directory"))
    }

    fn read(&self, _path: &str) -> Result<Vec<u8>, String> {
        match self.0 {
            Some("file") => Ok(vec![1, 2, 3]),
            _ => Err("EISDIR".to_string()),
        }
    }
}

/// What the Rust port did for one case: every effect in the recorded shape, and what the case returned.
fn replay(golden: &Value) -> (Vec<Value>, Value) {
    let input = &golden["input"];
    if let Some(channel) = input.get("channel").and_then(Value::as_str) {
        return match channel {
            "getLoginBackground" => (
                Vec::new(),
                json!(app_shell::login_background(
                    input["loginBackgroundPath"].as_str(),
                    &MadeFile(input["made"].as_str())
                )),
            ),
            "getCurrentChangelog" => {
                let read = match input["changelogText"].as_str() {
                    Some(text) => Ok(text.to_string()),
                    None => Err(ChangelogReadFailure {
                        code: "ENOENT".to_string(),
                    }),
                };
                let reply = app_shell::changelog(read);
                let effects = reply
                    .log
                    .iter()
                    .map(|message| json!({ "log": { "level": "error", "prefix": "Backend", "message": message } }))
                    .collect();
                (effects, reply.entry)
            }
            "getLatestReleases" => (Vec::new(), json!(app_shell::latest_releases())),
            other => panic!("unknown channel {other}"),
        };
    }

    let load = input["load"].as_str().unwrap();
    let platform = if load.starts_with("win32") {
        Platform::Windows
    } else if load.starts_with("darwin") {
        Platform::Mac
    } else {
        Platform::Linux
    };
    let script = Script {
        input,
        effects: RefCell::new(Vec::new()),
    };
    for call in 1..=input["calls"].as_u64().unwrap_or(1) {
        script.record(json!({ "deliver": call }));
        let facts = FrontendReadyFacts {
            first: call == 1,
            is_snap: load.contains("snap"),
            cli_no_gui: load.contains("nogui"),
            platform,
        };
        app_shell::frontend_ready(facts, &script);
    }
    (script.effects.into_inner(), Value::Null)
}

#[test]
fn every_recorded_app_shell_case_replays_with_its_named_differences() {
    let deltas = common::load(&family_dir());
    let mut changed: Vec<String> = Vec::new();
    for (name, golden) in goldens(&family_dir()) {
        let expected = common::apply(&name, &golden, &deltas, &mut changed);
        let (effects, returned) = replay(&golden);
        assert_eq!(effects, expected.effects, "{name}: the calls it made");
        assert_eq!(returned, expected.returned, "{name}: what it returned");
    }
    for delta in &deltas {
        assert!(
            changed.contains(&delta.name),
            "{}: names a difference no case shows",
            delta.name
        );
    }
}

#[test]
fn every_delta_names_cases_the_family_holds() {
    let cases: Vec<String> = goldens(&family_dir())
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    for delta in common::load(&family_dir()) {
        for case in delta.listed_cases() {
            assert!(cases.contains(&case), "{}: no case {case}", delta.name);
        }
    }
}

/// The probe's command line and its bound are the recording's, so the shell cannot drift from them.
#[test]
fn the_probe_command_and_bound_are_the_recorded_ones() {
    let golden = read_json(&family_dir().join("vc-three-entries-shows-the-dialog.json"));
    let run = golden["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|effect| effect.get("run"))
        .unwrap();
    assert_eq!(run["cmd"], app_shell::VC_PROBE_PROGRAM);
    assert_eq!(run["argv"], json!(app_shell::VC_PROBE_ARGS));
    assert_eq!(run["opts"]["timeoutMs"], app_shell::VC_PROBE_TIMEOUT_MS);
}
