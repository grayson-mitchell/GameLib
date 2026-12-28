//! Holds the `golden/quit` family to its floor (98.4-01) and replays it against `gamelib_app::quit` (98.4-03).
//!
//! The goldens were recorded from the real TypeScript `createQuitHandler` (`src/backend/testUtils/quitOracle/`, deleted with
//! `quitHandler.ts` in 98.4-06): a case holds the facts the run read (`input`: the lock flag, each read's reply or
//! rejection, the running-game list, the title lookups, the scripted dialog answer), every call the run made in order
//! (`effects`: each `t` call as key, default and params, the dialog as passed, then the teardown calls) and how it settled.
//! Texts are recorded as keys, never catalogue wording. This file loads the family and refuses a shrunken one: the case count is held
//! by `QUIT_CASE_FLOOR` here as well as by `MANIFEST.json`, so a family cannot shrink by editing one file, and each
//! group of cases has its own floor so one behaviour cannot be deleted while the total stays up.
//!
//! The replay gives the port scripted ports: each call is compared with the next recorded effect, in order, and answered with
//! what the recording answered. The golden is first run through `quit/deltas.json`, so an intended difference (the dropped
//! lock-file read, the dropped TypeScript teardown calls, the dropped Steam release) is a named delta and any other difference
//! fails. The dialog's recorded button maps to a named answer: only the second button ends the quit.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use gamelib_app::links::Text;
use gamelib_app::quit::{self, QuitAnswer, QuitPorts, QuitPrompt};
use serde_json::{json, Value};

mod common;

/// The fewest cases the family may hold, so deleting goldens (or lowering the JSON alone) cannot turn the replay vacuous.
const QUIT_CASE_FLOOR: usize = 62;

/// The fewest cases each group of the family holds, by case-name prefix.
const GROUP_FLOORS: [(&str, usize); 11] = [
    ("games-", 25),
    ("yes-", 5),
    ("hosting-", 4),
    ("game-read-", 3),
    ("queue-", 2),
    ("download-only-", 3),
    ("download-and-", 2),
    ("game-only-", 3),
    ("bridge-hosting-only-", 3),
    ("lock-file-", 5),
    ("everything-running-", 3),
];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/quit")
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
    if cases.len() < QUIT_CASE_FLOOR {
        return Err(format!(
            "{} cases, below the floor of {QUIT_CASE_FLOOR}",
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
    if floor < QUIT_CASE_FLOOR {
        return Err(format!("MANIFEST floor {floor} below {QUIT_CASE_FLOOR}"));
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
        "gamelib-app-golden-quit-{}-{tag}",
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
    fs::remove_file(copy.join("nothing-running.json")).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("below the floor"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

#[test]
fn a_planted_shrink_with_the_manifest_lowered_to_match_fails() {
    let copy = copy_family("lowered");
    fs::remove_file(copy.join("nothing-running.json")).unwrap();
    let count = QUIT_CASE_FLOOR - 1;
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
    // Swap one `games-` case for a case of another name: the total holds, the group does not.
    let from = copy.join("games-several.json");
    let to = copy.join("zz-extra.json");
    let mut golden = read_json(&from);
    golden["case"] = Value::String("zz-extra".to_string());
    fs::remove_file(&from).unwrap();
    fs::write(&to, golden.to_string()).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("games-"), "{error}");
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

/// The options the TypeScript handed `showMessageBox`: the shell joins the sentences with one space.
fn options(prompt: &QuitPrompt) -> Value {
    json!({
        "title": token(&prompt.title),
        "message": prompt.message.iter().map(token).collect::<Vec<_>>().join(" "),
        "buttons": prompt.buttons.iter().map(token).collect::<Vec<_>>(),
        "cancelId": prompt.cancel_id,
    })
}

/// Answers each call with the reply recorded for it, in the recorded order.
struct Scripted<'a> {
    name: &'a str,
    remaining: RefCell<VecDeque<Value>>,
    /// The `stop_games` calls the run made, in order. The TypeScript had no such call, so they are held to `STOPS` and not to
    /// the recorded effects.
    stops: RefCell<Vec<Vec<(String, String)>>>,
}

/// The games the replay must see stopped, by case: every other case stops none (98.5-19). Each is the distinct list the run read
/// afresh after its "Yes" (a Steam game GameLib follows is in it since 98.5-32; no recorded case answers Yes with one, so
/// `quit.rs` holds that case as a plain test).
const STOPS: [(&str, &[(&str, &str)]); 1] =
    [("games-one-titled-then-yes", &[("legendary", "Quail")])];

impl Scripted<'_> {
    /// The next recorded effect, which must be the call `call`.
    fn next(&self, call: &str) -> Value {
        let effect = self
            .remaining
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("{}: {call} after the last recorded effect", self.name));
        assert_eq!(effect["call"], json!(call), "{}: {effect}", self.name);
        effect
    }

    /// What the call answered: its reply, or the rejection or throw as an error.
    fn answer(effect: &Value) -> Result<Value, String> {
        for failure in ["reject", "throws"] {
            if let Some(error) = effect.get(failure) {
                return Err(error.as_str().unwrap().to_string());
            }
        }
        Ok(effect["reply"].clone())
    }

    fn read(&self, call: &str) -> Result<Value, String> {
        Self::answer(&self.next(call))
    }
}

impl QuitPorts for Scripted<'_> {
    fn downloads_running(&self) -> Result<Value, String> {
        self.read("isRunning")
    }

    fn bridge_hosting(&self) -> Result<Value, String> {
        self.read("isBridgeHosting")
    }

    fn games_running(&self) -> Result<Value, String> {
        self.read("isGameRunning")
    }

    fn running_games(&self) -> Result<Value, String> {
        self.read("runningGames")
    }

    fn game_title(&self, runner: &str, key: &str) -> Result<Value, String> {
        let effect = self.next("gameTitle");
        assert_eq!(
            (effect["runner"].as_str(), effect["key"].as_str()),
            (Some(runner), Some(key)),
            "{}",
            self.name
        );
        Self::answer(&effect)
    }

    fn ask(&self, prompt: &QuitPrompt) -> Result<QuitAnswer, String> {
        let effect = self.next("showMessageBox");
        assert_eq!(effect["options"], options(prompt), "{}", self.name);
        if let Some(error) = effect.get("reject") {
            return Err(error.as_str().unwrap().to_string());
        }
        // Button 1 is "Yes"; button 0 and a dismissal (which answers `cancelId`, 0) stay.
        Ok(if effect["response"] == 1 {
            QuitAnswer::QuitAndEnd
        } else {
            QuitAnswer::Stay
        })
    }

    fn mark_quitting(&self) -> Result<(), String> {
        Self::answer(&self.next("markQuitting")).map(drop)
    }

    fn stop_games(&self, games: &[(String, String)]) -> Result<u32, String> {
        self.stops.borrow_mut().push(games.to_vec());
        Ok(u32::try_from(games.len()).unwrap())
    }

    fn kill_tracked(&self) -> Result<u32, String> {
        Self::answer(&self.next("killTrackedRust")).map(|ended| ended.as_u64().unwrap() as u32)
    }

    fn log_error(&self, message: &str) {
        let effect = self.next("logError");
        assert_eq!(effect["message"], json!(message), "{}", self.name);
    }

    fn exit(&self) {
        self.next("exit");
    }
}

#[test]
fn every_recorded_quit_replays_with_its_named_differences() {
    let deltas = common::load(&family_dir());
    let mut changed: Vec<String> = Vec::new();
    for (name, golden) in goldens(&family_dir()) {
        let expected = common::apply(&name, &golden, &deltas, &mut changed);
        let ports = Scripted {
            name: &name,
            remaining: RefCell::new(expected.effects.iter().cloned().collect()),
            stops: RefCell::new(Vec::new()),
        };
        let settle = match quit::run(&ports) {
            Ok(()) => json!("resolved"),
            Err(error) => json!({ "rejected": error }),
        };
        assert_eq!(settle, expected.settle, "{name}: how it settled");
        assert!(
            ports.remaining.borrow().is_empty(),
            "{name}: effects never made: {:?}",
            ports.remaining.borrow()
        );
        let wanted: Vec<Vec<(String, String)>> = STOPS
            .iter()
            .filter(|(case, _)| *case == name)
            .map(|(_, games)| {
                games
                    .iter()
                    .map(|(runner, key)| ((*runner).to_string(), (*key).to_string()))
                    .collect()
            })
            .collect();
        assert_eq!(*ports.stops.borrow(), wanted, "{name}: the games stopped");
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

/// Nothing is ended before the person said "Yes" (T-98.4-07): in every recorded case that never reached a "Yes", no kill, mark
/// or teardown call is recorded, and every recorded kill follows the queue's mark.
#[test]
fn no_recorded_quit_ends_anything_without_a_yes() {
    let mut refusals = 0;
    for (name, golden) in goldens(&family_dir()) {
        let calls: Vec<&str> = golden["effects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|effect| effect["call"].as_str())
            .collect();
        let yes = golden["effects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|effect| effect["call"] == "showMessageBox" && effect["response"] == 1);
        if yes {
            let mark = calls.iter().position(|call| *call == "markQuitting");
            let kill = calls.iter().position(|call| *call == "killTrackedRust");
            assert!(mark < kill, "{name}: killed before marking the queue");
            continue;
        }
        if calls.contains(&"showMessageBox") {
            refusals += 1;
        }
        for ended in [
            "markQuitting",
            "killTrackedRust",
            "killAllTracked",
            "abortAll",
        ] {
            assert!(!calls.contains(&ended), "{name}: {ended} without a yes");
        }
    }
    assert!(refusals >= 10, "{refusals}");
}
