//! Holds the `golden/oauth_capture` family to its floor (98.4-02) and replays it against `gamelib_app::oauth_capture` (98.4-04).
//!
//! The goldens were recorded from the real TypeScript `matchOAuthRedirect`, `captureOAuthLogin` and the `oauthCaptureLogin`
//! handler's validation (`src/backend/testUtils/oauthCaptureOracle/`, deleted with `oauthLoginCapture.ts` in 98.4-10): a case
//! holds the facts the run read (`input`: the runner and URL, the platform load, the `GAMELIB_OAUTH_UA_<RUNNER>` override, the
//! scripted seam replies and clock steps), every seam call and log line it made in order with its clock reading (`effects`)
//! and what it returned. Every code is a synthetic fixture value and no log line carries a code or a full URL. This file
//! loads the family and refuses a shrunken one: the case count is held by `OAUTH_CAPTURE_CASE_FLOOR` here as well as by
//! `MANIFEST.json`, so a family cannot shrink by editing one file, and each group of cases has its own floor so one behaviour
//! cannot be deleted while the total stays up.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use gamelib_app::oauth_capture::{
    self, CaptureRequest, LogLevel, LoginEvent, OAuthPorts, OAuthRunner, Taken,
};
use gamelib_app::Platform;
use serde_json::{json, Value};

mod common;

/// The fewest cases the family may hold, so deleting goldens (or lowering the JSON alone) cannot turn the replay vacuous.
const OAUTH_CAPTURE_CASE_FLOOR: usize = 101;

/// The fewest cases each group of the family holds, by case-name prefix.
const GROUP_FLOORS: [(&str, usize); 4] = [
    ("match-", 36),
    ("poll-", 32),
    ("ua-", 16),
    ("validate-", 17),
];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/oauth_capture")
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
    if cases.len() < OAUTH_CAPTURE_CASE_FLOOR {
        return Err(format!(
            "{} cases, below the floor of {OAUTH_CAPTURE_CASE_FLOOR}",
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
    if floor < OAUTH_CAPTURE_CASE_FLOOR {
        return Err(format!(
            "MANIFEST floor {floor} below {OAUTH_CAPTURE_CASE_FLOOR}"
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
        "gamelib-app-golden-oauth-capture-{}-{tag}",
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
    fs::remove_file(copy.join("match-legendary-match.json")).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("below the floor"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

#[test]
fn a_planted_shrink_with_the_manifest_lowered_to_match_fails() {
    let copy = copy_family("lowered");
    fs::remove_file(copy.join("match-legendary-match.json")).unwrap();
    let count = OAUTH_CAPTURE_CASE_FLOOR - 1;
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
    // Swap one `match-` case for a case of another name: the total holds, the group does not.
    let from = copy.join("match-gog-match.json");
    let to = copy.join("zz-extra.json");
    let mut golden = read_json(&from);
    golden["case"] = Value::String("zz-extra".to_string());
    fs::remove_file(&from).unwrap();
    fs::write(&to, golden.to_string()).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("match-"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

// ----- the replay ---------------------------------------------------------------------------------------------------------

/// The case's login window and clock, scripted from its input. Every call is recorded in the shape the recorder wrote, with the
/// clock reading it was made at, so the whole run is compared with the golden in one piece.
struct Script {
    now: Cell<u64>,
    /// How far the recording's clock ran: a wait that would pass it is the app shutting down.
    total: u64,
    exhausted: Cell<bool>,
    open: Value,
    takes: RefCell<VecDeque<Value>>,
    close: Value,
    effects: RefCell<Vec<Value>>,
}

impl Script {
    fn new(input: &Value) -> Script {
        let total = input["advance"]
            .as_array()
            .unwrap()
            .iter()
            .map(|step| step.as_u64().unwrap())
            .sum();
        Script {
            now: Cell::new(0),
            total,
            exhausted: Cell::new(false),
            open: input
                .get("open")
                .cloned()
                .unwrap_or(json!({ "label": "oauth-capture-0" })),
            takes: RefCell::new(
                input["takes"]
                    .as_array()
                    .map(|takes| takes.iter().cloned().collect())
                    .unwrap_or_default(),
            ),
            close: input.get("close").cloned().unwrap_or(Value::Null),
            effects: RefCell::new(Vec::new()),
        }
    }

    fn record(&self, effect: Value) {
        self.effects.borrow_mut().push(effect);
    }
}

impl OAuthPorts for Script {
    fn open(&self, url: &str, user_agent: &str) -> Result<String, String> {
        self.record(json!({
            "at": self.now.get(),
            "open": { "url": url, "visible": true, "userAgent": user_agent },
        }));
        if let Some(delay) = self.open.get("delayMs").and_then(Value::as_u64) {
            self.now.set(self.now.get() + delay);
        }
        match self.open.get("reject") {
            Some(error) => Err(error.as_str().unwrap().to_string()),
            None => Ok(self.open["label"].as_str().unwrap().to_string()),
        }
    }

    fn take_events(&self, label: &str, deadline_ms: u64) -> Taken {
        self.record(json!({ "at": self.now.get(), "takeEvents": label }));
        let take = self
            .takes
            .borrow_mut()
            .pop_front()
            .unwrap_or(json!({ "events": [] }));
        let finished = self.now.get() + take.get("delayMs").and_then(Value::as_u64).unwrap_or(0);
        if finished > deadline_ms {
            self.now.set(deadline_ms);
            return Taken::DeadlineReached;
        }
        self.now.set(finished);
        if let Some(error) = take.get("reject") {
            return Taken::Failed(error.as_str().unwrap().to_string());
        }
        Taken::Events(
            take["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|event| LoginEvent {
                    event: event["event"].as_str().unwrap().to_string(),
                    url: event["url"].as_str().unwrap().to_string(),
                })
                .collect(),
        )
    }

    fn close(&self, label: &str) -> Result<(), String> {
        self.record(json!({ "at": self.now.get(), "close": label }));
        match self.close.get("reject") {
            // The log line renders an error as `Error: <message>`.
            Some(error) => Err(format!("Error: {}", error.as_str().unwrap())),
            None => Ok(()),
        }
    }

    fn now_ms(&self) -> u64 {
        self.now.get()
    }

    fn sleep(&self, ms: u64) {
        if self.now.get() + ms > self.total {
            self.now.set(self.total);
            self.exhausted.set(true);
        } else {
            self.now.set(self.now.get() + ms);
        }
    }

    fn shutdown_requested(&self) -> bool {
        self.exhausted.get()
    }

    fn log(&self, level: LogLevel, message: &str) {
        let level = match level {
            LogLevel::Debug => "debug",
            LogLevel::Info => "info",
            LogLevel::Warning => "warning",
            LogLevel::Error => "error",
        };
        self.record(json!({
            "log": { "level": level, "message": message, "at": self.now.get() },
        }));
    }
}

/// What the Rust port did for one case: every effect in the recorded shape, and what the case returned.
fn replay(name: &str, golden: &Value) -> (Vec<Value>, Value) {
    let input = &golden["input"];
    if name.starts_with("match-") {
        let Some(runner) = OAuthRunner::parse(input["runner"].as_str().unwrap()) else {
            // A runner outside the three cannot be named to the port; the TypeScript's `?? null` is the type system here.
            return (Vec::new(), Value::Null);
        };
        let matching = oauth_capture::match_redirect(runner, input["url"].as_str().unwrap());
        let effects = matching
            .warning
            .iter()
            .map(|message| json!({ "log": { "level": "warning", "message": message } }))
            .collect();
        let returned = matching.found.map_or(
            Value::Null,
            |found| json!({ "code": found.code, "redirectUrl": found.redirect_url }),
        );
        return (effects, returned);
    }

    let mut script = Script::new(input);
    if !name.starts_with("validate-") {
        let runner = OAuthRunner::parse(input["runner"].as_str().unwrap()).unwrap();
        return finish(input, script, runner, input["url"].as_str().unwrap());
    }
    match oauth_capture::validate(input["args"].as_array().unwrap()) {
        Ok(valid) => {
            if let Some(message) = input.get("seamThrows").and_then(Value::as_str) {
                // No login-window seam slot exists in Rust: the window is opened by the shell, which can fail.
                script.open["reject"] = json!(message);
            }
            finish(input, script, valid.runner, &valid.url)
        }
        Err(message) => {
            let outcome = json!({ "status": "error", "message": message });
            (vec![json!({ "at": 0, "settled": outcome })], outcome)
        }
    }
}

fn finish(input: &Value, script: Script, runner: OAuthRunner, url: &str) -> (Vec<Value>, Value) {
    // The validation cases did not set a platform: the recorder ran them on the recording host, a Mac, which is what gog's agent shows.
    let platform = Platform::from_node_name(input["platform"].as_str().unwrap_or("darwin"));
    let ua_override = input
        .get("env")
        .and_then(|env| env.get(runner.override_variable()))
        .and_then(Value::as_str);
    let mut request = CaptureRequest::new(runner, url, platform, ua_override);
    if let Some(options) = input.get("options").filter(|options| options.is_object()) {
        if let Some(deadline) = options["deadlineMs"].as_u64() {
            request.deadline_ms = deadline;
        }
        if let Some(poll) = options["pollMs"].as_u64() {
            request.poll_ms = poll;
        }
    }
    let outcome = oauth_capture::run(&request, &script).to_json();
    script.record(json!({ "at": script.now.get(), "settled": outcome }));
    (script.effects.into_inner(), outcome)
}

#[test]
fn every_recorded_capture_replays_with_its_named_differences() {
    let deltas = common::load(&family_dir());
    let mut changed: Vec<String> = Vec::new();
    for (name, golden) in goldens(&family_dir()) {
        let expected = common::apply(&name, &golden, &deltas, &mut changed);
        let (effects, returned) = replay(&name, &golden);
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

/// T-98.4-08: no log line of any replayed case carries a code or a URL's query, and a host line carries nothing past the host.
#[test]
fn no_replayed_log_line_carries_a_code_or_a_full_url() {
    for (name, golden) in goldens(&family_dir()) {
        for effect in replay(&name, &golden).0 {
            let Some(message) = effect["log"]["message"].as_str() else {
                continue;
            };
            assert!(!message.contains("fixture"), "{name}: {message}");
            assert!(!message.contains("code="), "{name}: {message}");
            assert!(!message.contains('?'), "{name}: {message}");
            if message.contains("://") {
                // Only the nile mismatch names an origin, and an origin has no path.
                assert!(
                    message.contains("origin-mismatch origin="),
                    "{name}: {message}"
                );
                let origin = message.rsplit("origin=").next().unwrap();
                assert!(
                    !origin.trim_start_matches("https://").contains('/'),
                    "{name}: {message}"
                );
            }
        }
    }
}
