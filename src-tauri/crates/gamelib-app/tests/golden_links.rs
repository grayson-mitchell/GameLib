//! Holds the `golden/links` family to its floor (98.4-01) and replays it against `gamelib_app::links` (98.4-03).
//!
//! The replay gives the port scripted ports: each call is compared with the next recorded effect, in order, and answered with
//! what the recording answered (the library and the dialog answers come from the case's `input`). The first call that is not
//! the next effect fails, and every effect must be consumed. The golden is first run through `links/deltas.json`, so an
//! intended difference is a named delta and any other difference fails.
//!
//! The goldens were recorded from the real TypeScript `handleProtocol` (`src/backend/testUtils/linksOracle/`, deleted with
//! `protocol.ts` in 98.4-08): a case holds the facts the run read (`input`: the argv, the cold or warm clock, `--no-gui`,
//! the library, the scripted dialog answers), every call the run made in order (`effects`) and how it settled. Texts are
//! recorded as keys, never catalogue wording. This file loads the family and refuses a shrunken one: the case count is held
//! by `LINKS_CASE_FLOOR` here as well as by `MANIFEST.json`, so a family cannot shrink by editing one file, and each
//! group of cases has its own floor so one behaviour cannot be deleted while the total stays up.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use gamelib_app::files::Flavour;
use gamelib_app::links::{
    self, ConfirmAnswer, InstallAnswer, LaunchRequest, LinkContext, LinkGame, LinkPorts, Message,
    Part, Prompt, Text,
};
use gamelib_app::mac32::Level;
use gamelib_app::uninstall::Runner;
use serde_json::{json, Value};

mod common;

/// The fewest cases the family may hold, so deleting goldens (or lowering the JSON alone) cannot turn the replay vacuous.
const LINKS_CASE_FLOOR: usize = 107;

/// The fewest cases each group of the family holds, by case-name prefix.
const GROUP_FLOORS: [(&str, usize); 8] = [
    ("no-gui-", 23),
    ("path-form-", 9),
    ("query-", 11),
    ("args-", 6),
    ("alt-exe-", 9),
    ("hide-", 8),
    ("cold-", 5),
    ("not-installed-", 5),
];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/links")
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
    if cases.len() < LINKS_CASE_FLOOR {
        return Err(format!(
            "{} cases, below the floor of {LINKS_CASE_FLOOR}",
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
    if floor < LINKS_CASE_FLOOR {
        return Err(format!("MANIFEST floor {floor} below {LINKS_CASE_FLOOR}"));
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
        for member in ["input", "effects", "settle"] {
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
        "gamelib-app-golden-links-{}-{tag}",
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
    fs::remove_file(copy.join("ping.json")).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("below the floor"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

#[test]
fn a_planted_shrink_with_the_manifest_lowered_to_match_fails() {
    let copy = copy_family("lowered");
    fs::remove_file(copy.join("ping.json")).unwrap();
    let count = LINKS_CASE_FLOOR - 1;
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
    // Swap one `no-gui-` case for a case of another name: the total holds, the group does not.
    let from = copy.join("no-gui-gui-false-hides.json");
    let to = copy.join("zz-extra.json");
    let mut golden = read_json(&from);
    golden["case"] = Value::String("zz-extra".to_string());
    fs::remove_file(&from).unwrap();
    fs::write(&to, golden.to_string()).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("no-gui-"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

// ----- the replay ---------------------------------------------------------------------------------------------------------

/// A text as the recorder's `t` fake printed it: the key, the default and the values, so a golden names which sentence was
/// asked for and never catalogue wording.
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

fn render(message: &Message) -> String {
    message
        .0
        .iter()
        .map(|part| match part {
            Part::Raw(text) => text.clone(),
            Part::Text(text) => token(text),
        })
        .collect()
}

/// The options the TypeScript handed `showMessageBox`.
fn options(prompt: &Prompt) -> Value {
    let mut options = json!({
        "title": render(&prompt.title),
        "message": render(&prompt.message),
        "buttons": prompt.buttons.iter().map(token).collect::<Vec<_>>(),
        "cancelId": prompt.cancel_id,
        "icon": "/icon.png",
    });
    if prompt.warning {
        options["type"] = json!("warning");
    }
    if let Some(detail) = &prompt.detail {
        options["detail"] = json!(render(detail));
    }
    if let Some(default_id) = prompt.default_id {
        options["defaultId"] = json!(default_id);
    }
    options
}

/// Answers each call with the reply recorded for it, in the recorded order.
struct Scripted<'a> {
    name: &'a str,
    input: &'a Value,
    remaining: RefCell<VecDeque<Value>>,
    /// The count the last `inAppDialogRaiseCount` effect recorded (see `in_app_dialog_raise_count`).
    last_count: Cell<u64>,
}

impl Scripted<'_> {
    /// The next recorded effect, which must carry the member `kind`: what it was asked, and the whole effect.
    fn call(&self, kind: &str) -> (Value, Value) {
        let effect = self
            .remaining
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("{}: {kind} after the last recorded effect", self.name));
        let asked = effect
            .get(kind)
            .unwrap_or_else(|| panic!("{}: {kind} where {effect} was recorded", self.name))
            .clone();
        (asked, effect)
    }

    /// A recorded rejection, as the error a port answers.
    fn rejection(effect: &Value) -> Option<String> {
        effect
            .get("reject")
            .map(|error| error.as_str().unwrap().to_string())
    }

    /// The dialog's recorded answer: the pressed button, or the rejection.
    fn dialog(&self, prompt: &Prompt) -> Result<u64, String> {
        let (asked, effect) = self.call("dialog");
        assert_eq!(asked, options(prompt), "{}", self.name);
        match Self::rejection(&effect) {
            Some(error) => Err(error),
            None => Ok(effect["response"].as_u64().unwrap()),
        }
    }
}

impl LinkPorts for Scripted<'_> {
    fn refresh_installed(&self, runner: Runner) -> Result<(), String> {
        let (asked, effect) = self.call("refreshInstalled");
        assert_eq!(asked, json!(runner.as_str()), "{}", self.name);
        Self::rejection(&effect).map_or(Ok(()), Err)
    }

    fn find_game(&self, runner: Runner, app_name: &str) -> Option<LinkGame> {
        let (asked, effect) = self.call("lookup");
        assert_eq!(asked, json!("getGameInfo"), "{}", self.name);
        assert_eq!(
            (effect["runner"].as_str(), effect["appName"].as_str()),
            (Some(runner.as_str()), Some(app_name)),
            "{}",
            self.name
        );
        let entry = &self.input["library"][runner.as_str()][app_name];
        entry.is_object().then(|| LinkGame {
            app_name: app_name.to_string(),
            runner,
            title: entry["title"].as_str().unwrap().to_string(),
            installed: entry["installed"].as_bool().unwrap(),
            install_path: entry["installPath"].as_str().map(str::to_string),
        })
    }

    fn ignores_game_updates(&self, runner: Runner, app_name: &str) -> bool {
        let (asked, effect) = self.call("lookup");
        assert_eq!(asked, json!("getSettings"), "{}", self.name);
        assert_eq!(
            (effect["runner"].as_str(), effect["appName"].as_str()),
            (Some(runner.as_str()), Some(app_name)),
            "{}",
            self.name
        );
        self.input["ignoreGameUpdates"] == json!(true)
    }

    fn hide_window_on_protocol_launch(&self) -> bool {
        let (asked, _) = self.call("config");
        assert_eq!(asked, json!("getSettings"), "{}", self.name);
        self.input["hideOnProtocolLaunch"] == json!(true)
    }

    fn confirm_launch(&self, prompt: &Prompt) -> Result<ConfirmAnswer, String> {
        // Only an explicit press of "Launch" (button 1) launches; the recorder answers a dismissal with its `cancelId`.
        self.dialog(prompt).map(|button| {
            if button == 1 {
                ConfirmAnswer::Launch
            } else {
                ConfirmAnswer::DontLaunch
            }
        })
    }

    fn offer_install(&self, prompt: &Prompt) -> Result<InstallAnswer, String> {
        self.dialog(prompt).map(|button| {
            if button == 0 {
                InstallAnswer::Install
            } else {
                InstallAnswer::Decline
            }
        })
    }

    fn hide_main_window(&self) {
        let (asked, _) = self.call("window");
        assert_eq!(asked, json!("hide"), "{}", self.name);
    }

    fn raise_main_window(&self) {
        let (asked, _) = self.call("window");
        assert_eq!(asked, json!("raise"), "{}", self.name);
    }

    fn push_install(&self, app_name: &str, runner: Runner) {
        let (asked, _) = self.call("send");
        assert_eq!(
            asked,
            json!(["installGame", app_name, runner.as_str()]),
            "{}",
            self.name
        );
    }

    fn launch(&self, request: &LaunchRequest) -> Result<Option<String>, String> {
        let (asked, effect) = self.call("launch");
        let mut expected = json!({
            "appName": request.app_name,
            "runner": request.runner.as_str(),
            "skipVersionCheck": request.skip_version_check,
            "args": request.args,
        });
        if let Some(executable) = &request.alt_exe {
            expected["launchArguments"] = json!({ "type": "altExe", "executable": executable });
        }
        assert_eq!(asked, expected, "{}", self.name);
        if let Some(error) = Self::rejection(&effect) {
            return Err(error);
        }
        Ok(effect["reply"]["status"].as_str().map(str::to_string))
    }

    fn launch_steam(&self, app_id: &str) -> Result<bool, String> {
        let (asked, _) = self.call("steamLaunch");
        assert_eq!(asked, json!(app_id), "{}", self.name);
        Ok(self.input["steamLaunch"] != json!(false))
    }

    fn in_app_dialog_raise_count(&self) -> u64 {
        // The TypeScript read the count only under `--no-gui`, around the whole link. The port also reads it around the launch
        // (98.5-18, so a failure that left its own dialog is not boxed twice): a read with no recorded counterpart answers the
        // last recorded count without consuming an effect, so the recorded reads keep their place in the order.
        let recorded = self
            .remaining
            .borrow()
            .front()
            .is_some_and(|effect| effect.get("inAppDialogRaiseCount").is_some());
        if recorded {
            let (asked, _) = self.call("inAppDialogRaiseCount");
            self.last_count.set(asked.as_u64().unwrap());
        }
        self.last_count.get()
    }

    fn show_launch_failed(&self, message: &Text) {
        let (asked, _) = self.call("launchFailed");
        let title = &message
            .params
            .iter()
            .find(|(name, _)| *name == "title")
            .expect("the launch-failed text carries the title")
            .1;
        assert_eq!(
            asked,
            json!({ "key": message.key, "default": message.default, "title": title }),
            "{}",
            self.name
        );
    }

    fn show_not_found(&self, message: &Text) {
        let (asked, _) = self.call("notice");
        assert_eq!(
            asked,
            json!({ "key": message.key, "default": message.default }),
            "{}",
            self.name
        );
    }

    fn exiting(&self) -> bool {
        false
    }

    fn exit_app(&self) {
        let (asked, _) = self.call("window");
        assert_eq!(asked, json!("quit"), "{}", self.name);
    }

    fn log(&self, level: Level, message: &str) {
        let (asked, _) = self.call("log");
        let level = match level {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        };
        assert_eq!(
            asked,
            json!({ "level": level, "prefix": "ProtocolHandler", "message": message }),
            "{}",
            self.name
        );
    }
}

#[test]
fn every_recorded_link_replays_with_its_named_differences() {
    let deltas = common::load(&family_dir());
    let mut changed: Vec<String> = Vec::new();
    for (name, golden) in goldens(&family_dir()) {
        let input = &golden["input"];
        let expected = common::apply(&name, &golden, &deltas, &mut changed);
        let argv: Vec<&str> = input["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|arg| arg.as_str().unwrap())
            .collect();
        let ports = Scripted {
            name: &name,
            input,
            remaining: RefCell::new(expected.effects.iter().cloned().collect()),
            last_count: Cell::new(0),
        };
        let ctx = LinkContext {
            cold: links::is_cold(
                input["frontendReady"].as_bool().unwrap(),
                input["uptime"].as_f64().unwrap(),
            ),
            cli_no_gui: input["noGui"].as_bool().unwrap(),
            flavour: Flavour::Posix,
        };
        let (settle, returned) = match links::first_link_arg(&argv) {
            None => (json!("resolved"), Value::Null),
            Some(url) => match links::handle(url, ctx, &ports) {
                Ok(None) => (json!("resolved"), Value::Null),
                Ok(Some(status)) => (json!("resolved"), json!({ "status": status })),
                Err(error) => (json!({ "rejected": error }), Value::Null),
            },
        };
        assert_eq!(settle, expected.settle, "{name}: how it settled");
        assert_eq!(returned, expected.returned, "{name}: what it returned");
        assert!(
            ports.remaining.borrow().is_empty(),
            "{name}: effects never made: {:?}",
            ports.remaining.borrow()
        );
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

/// A link may carry arguments or an `altExe` only through the confirm (D-06): no recorded case launches with either unless the
/// confirm was shown and answered "Launch" first.
#[test]
fn no_recorded_launch_carries_link_parameters_unconfirmed() {
    let mut confirmed_launches = 0;
    for (name, golden) in goldens(&family_dir()) {
        let effects = golden["effects"].as_array().unwrap();
        let mut launch_confirmed = false;
        for effect in effects {
            if effect["dialog"]["type"] == "warning" {
                launch_confirmed = effect["response"] == 1;
            }
            let Some(request) = effect.get("launch") else {
                continue;
            };
            let carries = !request["args"].as_array().unwrap().is_empty()
                || request.get("launchArguments").is_some();
            if carries {
                assert!(
                    launch_confirmed,
                    "{name}: launched with parameters unconfirmed"
                );
                confirmed_launches += 1;
            }
        }
    }
    assert!(confirmed_launches >= 8, "{confirmed_launches}");
}
