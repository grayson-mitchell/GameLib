//! Holds the `golden/boot_jobs` family to its floor (98.4-02) and replays it against `gamelib_app::boot_jobs` (98.4-04).
//!
//! The goldens were recorded from the real TypeScript boot jobs (`src/backend/testUtils/bootJobsOracle/`, deleted with the
//! TypeScript in 98.4-11): the releases fetch with its two listeners (the anticheat decision and the wine call), the
//! store-user reconcile (only an exact `false` deletes `userInfo`), the Rosetta probe, the boot facts line and the asset-root
//! check. A case holds the facts the run read (`input`), every call the run made in order (`effects`) and what it returned.
//! Machine facts are pinned and every temp path is masked as `<tmp>`; texts are recorded as keys. This file loads the family
//! and refuses a shrunken one: the case count is held by `BOOT_JOBS_CASE_FLOOR` here as well as by `MANIFEST.json`, so a family
//! cannot shrink by editing one file, and each group of cases has its own floor so one behaviour cannot be deleted while the
//! total stays up.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};

use gamelib_app::boot_jobs::{
    self, AnticheatStep, AssetRootFacts, BootFacts, Reconcile, ReleasesPlan, RosettaProbe,
};
use gamelib_app::links::Text;
use gamelib_app::{LogLevel, Platform};
use serde_json::{json, Value};

mod common;

/// The fewest cases the family may hold, so deleting goldens (or lowering the JSON alone) cannot turn the replay vacuous.
const BOOT_JOBS_CASE_FLOOR: usize = 64;

/// The fewest cases each group of the family holds, by case-name prefix.
const GROUP_FLOORS: [(&str, usize); 5] = [
    ("releases-", 24),
    ("reconcile-", 15),
    ("rosetta-", 9),
    ("boot-facts-", 6),
    ("asset-root-", 10),
];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/boot_jobs")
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
    if cases.len() < BOOT_JOBS_CASE_FLOOR {
        return Err(format!(
            "{} cases, below the floor of {BOOT_JOBS_CASE_FLOOR}",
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
    if floor < BOOT_JOBS_CASE_FLOOR {
        return Err(format!(
            "MANIFEST floor {floor} below {BOOT_JOBS_CASE_FLOOR}"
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
        "gamelib-app-golden-boot-jobs-{}-{tag}",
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
    fs::remove_file(copy.join("releases-windows-skips-the-fetch.json")).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("below the floor"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

#[test]
fn a_planted_shrink_with_the_manifest_lowered_to_match_fails() {
    let copy = copy_family("lowered");
    fs::remove_file(copy.join("releases-windows-skips-the-fetch.json")).unwrap();
    let count = BOOT_JOBS_CASE_FLOOR - 1;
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
    // Swap one `releases-` case for a case of another name: the total holds, the group does not.
    let from = copy.join("releases-mac-fetches-and-asks-with-the-mac-hash.json");
    let to = copy.join("zz-extra.json");
    let mut golden = read_json(&from);
    golden["case"] = Value::String("zz-extra".to_string());
    fs::remove_file(&from).unwrap();
    fs::write(&to, golden.to_string()).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("releases-"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

// ----- the replay ---------------------------------------------------------------------------------------------------------
//
// The module answers decisions; the shell sequences them. This replay is the sequencer for the recording: it makes each call
// in the order the recorded run did, asks the module what to do at each step, and compares every call and log line.

/// A text as the recorder's `t` fake printed it: the key, the default and the values.
fn token(text: &Text) -> String {
    format!("[[t {} | {} | null]]", text.key, text.default)
}

/// The case's network, shell calls and store, scripted from its input. Every call is recorded in the shape the recorder wrote.
struct Script<'a> {
    input: &'a Value,
    effects: RefCell<Vec<Value>>,
    online: Cell<bool>,
}

impl Script<'_> {
    fn record(&self, effect: Value) {
        self.effects.borrow_mut().push(effect);
    }

    fn log(&self, level: LogLevel, prefix: &str, message: &str) {
        let level = match level {
            LogLevel::Debug => "debug",
            LogLevel::Info => "info",
            LogLevel::Warning => "warning",
            LogLevel::Error => "error",
        };
        self.record(json!({ "log": { "level": level, "prefix": prefix, "message": message } }));
    }

    fn invoke(&self, channel: &str, args: Value) {
        self.record(json!({ "rustInvoke": { "channel": channel, "args": args } }));
    }

    /// A scripted answer: `reject` and `throws` fail as the log renders an error; `resolve` answers (the recorder's
    /// `"undefined"` stands for JavaScript's `undefined`, which no JSON value is); no answer is `default`.
    fn answer(&self, member: &str, default: Value) -> Result<Value, String> {
        let Some(answer) = self.input.get(member) else {
            return Ok(default);
        };
        for failure in ["reject", "throws"] {
            if let Some(message) = answer.get(failure) {
                return Err(format!("Error: {}", message.as_str().unwrap()));
            }
        }
        Ok(match &answer["resolve"] {
            Value::String(text) if text == "undefined" => Value::Null,
            other => other.clone(),
        })
    }

    /// The online monitor's `runOnceWhenOnline`: `Ok(true)` when the work may run now or once the network is back, `Ok(false)` when
    /// the network never comes back, `Err` when the monitor refused.
    fn when_online(&self) -> Result<bool, String> {
        let deferred = self.input["online"] == "deferred" && !self.online.get();
        self.record(
            json!({ "runOnceWhenOnline": if deferred { "deferred" } else { "immediate" } }),
        );
        if let Some(message) = self.input.get("monitorThrows") {
            return Err(format!("Error: {}", message.as_str().unwrap()));
        }
        if !deferred {
            return Ok(true);
        }
        if self.input["goOnline"] == true {
            self.record(json!({ "online": true }));
            self.online.set(true);
            return Ok(true);
        }
        Ok(false)
    }
}

fn platform_of(load: &str) -> Platform {
    Platform::from_node_name(load)
}

fn replay_releases(script: &Script) {
    let input = script.input;
    let platform = platform_of(input["load"].as_str().unwrap());
    script.record(json!({ "listeners": 2 }));
    let ReleasesPlan::Fetch { url, .. } = boot_jobs::releases_plan(platform) else {
        return;
    };
    match script.when_online() {
        Err(error) => {
            return script.log(
                LogLevel::Warning,
                "Backend",
                &boot_jobs::fetch_not_started_line(&error),
            )
        }
        Ok(false) => return,
        Ok(true) => {}
    }
    script.record(json!({ "httpGet": { "url": url, "config": null } }));
    let fetched = match input.get("get") {
        None => Ok(input["releasesFile"].clone()),
        Some(get) => match get.get("reject") {
            Some(message) => Err(format!("Error: {}", message.as_str().unwrap())),
            None => Ok(get["data"].clone()),
        },
    };
    let data = match fetched {
        Ok(data) => data,
        Err(error) => {
            return script.log(
                LogLevel::Warning,
                "Backend",
                &boot_jobs::fetch_failed_line(&error),
            )
        }
    };
    let split = match boot_jobs::split_release_data(&data, platform) {
        Ok(split) => split,
        Err(warning) => return script.log(LogLevel::Warning, "Backend", &warning),
    };

    script.log(LogLevel::Debug, "Backend", boot_jobs::WINE_READY_LINE);
    script.invoke("wine_releases_info_ready", json!([split.wine_args]));
    if script.answer("wine", json!(null)).is_err() {
        // The recorder renders a failure of the wine call as its class, `Error: Error`.
        let line = boot_jobs::wine_check_failed_line("Error: Error");
        script.log(LogLevel::Error, "WineDownloader", &line);
    }

    script.log(LogLevel::Debug, "Backend", boot_jobs::ANTICHEAT_READY_LINE);
    script.invoke(
        "info_anticheat_status",
        json!([split.anticheat_status_args()]),
    );
    match boot_jobs::anticheat_after_status(&script.answer("status", json!({ "needed": false }))) {
        AnticheatStep::Stop => {}
        AnticheatStep::Warn(line) => script.log(LogLevel::Warning, "Backend", &line),
        AnticheatStep::WaitThenDownload => {
            if script.when_online() != Ok(true) {
                return;
            }
            script.invoke("info_anticheat_download", json!([{}]));
            if let Some(line) = boot_jobs::anticheat_after_download(
                &script.answer("download", json!({ "written": true })),
            ) {
                script.log(LogLevel::Warning, "Backend", &line);
            }
        }
    }
}

fn replay_reconcile(script: &Script) {
    match script.when_online() {
        Err(error) => {
            return script.log(
                LogLevel::Warning,
                "Backend",
                &boot_jobs::reconcile_not_started_line(&error),
            )
        }
        Ok(false) => return,
        Ok(true) => {}
    }
    script.invoke("legendary_is_logged_in", json!([]));
    match boot_jobs::reconcile(&script.answer("answer", json!(null))) {
        Reconcile::Keep => {}
        Reconcile::Warn(line) => script.log(LogLevel::Warning, "Backend", &line),
        Reconcile::Remove => {
            script.record(json!({
                "log": { "level": "info", "prefix": "Backend", "forceLog": true, "message": boot_jobs::USER_NOT_FOUND_LINE },
            }));
            script.record(json!({ "configStoreDelete": "userInfo" }));
            if let Some(message) = script.input.get("deleteThrows") {
                let line = boot_jobs::reconcile_failed_line(&format!(
                    "Error: {}",
                    message.as_str().unwrap()
                ));
                script.log(LogLevel::Warning, "Backend", &line);
            }
        }
    }
}

fn replay_rosetta(script: &Script) {
    let input = script.input;
    let is_mac = platform_of(input["load"].as_str().unwrap()) == Platform::Mac;
    if let Some(message) = input.get("i18nRejects") {
        if is_mac {
            let line =
                boot_jobs::rosetta_failed_line(&format!("Error: {}", message.as_str().unwrap()));
            return script.log(LogLevel::Warning, "Backend", &line);
        }
    }
    script.record(json!({ "i18nReady": "resolved" }));
    if !is_mac {
        return;
    }
    script.record(json!({
        "run": {
            "cmd": boot_jobs::ROSETTA_PROBE_PROGRAM,
            "argv": boot_jobs::ROSETTA_PROBE_ARGS,
            "opts": { "timeoutMs": boot_jobs::ROSETTA_PROBE_TIMEOUT_MS },
        },
    }));
    let probe = &input["probe"];
    let probe = if probe.get("throws").is_some() {
        None
    } else {
        Some(RosettaProbe {
            exit_code: probe["code"].as_i64().map(|code| code as i32),
            timed_out: probe["timedOut"].as_bool().unwrap_or(false),
        })
    };
    let decision = boot_jobs::rosetta(&probe);
    script.log(LogLevel::Info, "Backend", decision.line);
    let Some(prompt) = decision.prompt else {
        return;
    };
    script.record(json!({
        "messageBox": {
            "title": token(&prompt.title),
            "message": token(&prompt.message),
            "buttons": [prompt.button],
            "icon": input["icon"],
        },
    }));
    match input.get("dialogRejects") {
        Some(message) => {
            let line =
                boot_jobs::rosetta_failed_line(&format!("Error: {}", message.as_str().unwrap()));
            script.log(LogLevel::Warning, "Backend", &line);
        }
        None => script.log(LogLevel::Info, "Backend", prompt.then_line),
    }
}

fn replay_boot_facts(script: &Script) {
    let input = script.input;
    let cpus = input["cpus"].as_array().unwrap();
    let facts = BootFacts {
        platform: input["load"].as_str().unwrap(),
        arch: input["arch"].as_str().unwrap(),
        os_release: input["release"].as_str().unwrap(),
        cpu_model: cpus.first().and_then(Value::as_str),
        cpu_count: cpus.len(),
        memory_bytes: input["memoryBytes"].as_u64().unwrap(),
    };
    script.log(
        LogLevel::Info,
        "Backend",
        &boot_jobs::boot_facts_line(&facts),
    );
}

fn replay_asset_root(script: &Script) {
    let input = script.input;
    let tmp = "<tmp>/app/public";
    let names = |member: &str, default: Vec<&str>| -> Vec<String> {
        input.get(member).and_then(Value::as_array).map_or_else(
            || default.iter().map(|name| (*name).to_string()).collect(),
            |names| {
                names
                    .iter()
                    .map(|name| name.as_str().unwrap().to_string())
                    .collect()
            },
        )
    };
    let present = names("present", boot_jobs::RUNNER_BINARIES.to_vec());
    let present_native = names("presentNative", Vec::new());
    let arch = input["arch"].as_str().unwrap();
    let exists = |path: &str| {
        let parts: Vec<&str> = path.strip_prefix(tmp).unwrap().split('/').collect();
        // `/bin/<arch>/<platform>/<name>`
        let (folder, name) = (parts[2], parts[4].to_string());
        if folder == "x64" {
            present.contains(&name)
        } else {
            folder == arch && present_native.contains(&name)
        }
    };
    let facts = AssetRootFacts {
        public_dir: tmp,
        public_dir_exists: input["publicDir"] != false,
        platform: input["load"].as_str().unwrap(),
        arch,
    };
    for (level, line) in boot_jobs::asset_root_lines(&facts, &exists) {
        script.log(level, "Backend", &line);
    }
}

/// What the Rust port did for one case: every effect in the recorded shape.
fn replay(name: &str, golden: &Value) -> Vec<Value> {
    let script = Script {
        input: &golden["input"],
        effects: RefCell::new(Vec::new()),
        online: Cell::new(false),
    };
    match name.split('-').next().unwrap() {
        "releases" => replay_releases(&script),
        "reconcile" => replay_reconcile(&script),
        "rosetta" => replay_rosetta(&script),
        "boot" => replay_boot_facts(&script),
        "asset" => replay_asset_root(&script),
        other => panic!("{name}: no replay for {other}"),
    }
    script.effects.into_inner()
}

#[test]
fn every_recorded_boot_job_replays_with_its_named_differences() {
    let deltas = common::load(&family_dir());
    let mut changed: Vec<String> = Vec::new();
    for (name, golden) in goldens(&family_dir()) {
        let expected = common::apply(&name, &golden, &deltas, &mut changed);
        assert_eq!(
            replay(&name, &golden),
            expected.effects,
            "{name}: the calls it made"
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

/// The removal line is verbatim and forced, and nothing but an answer of exactly `false` produces it.
#[test]
fn no_recorded_reconcile_removes_the_user_unless_the_answer_was_false() {
    for (name, golden) in goldens(&family_dir()) {
        if !name.starts_with("reconcile-") {
            continue;
        }
        let removed = replay(&name, &golden)
            .iter()
            .any(|effect| effect.get("configStoreDelete").is_some());
        // A case may also never ask (the monitor refuses, the network never returns); a removal needs the `false` answer.
        if removed {
            assert_eq!(golden["input"]["answer"]["resolve"], false, "{name}");
        }
    }
}
