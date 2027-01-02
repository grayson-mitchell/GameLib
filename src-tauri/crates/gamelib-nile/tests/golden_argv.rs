//! The Rust replay of every recorded nile argv (92.2-04 recorded `golden/runner`): `NileCommand` is built from each
//! case's `entry` and `input`, and its argv, abort id, log prefix, sanitizer and observe flag must equal the case's
//! `runnerCalls[0]` word for word.
//!
//! The one value an input does not carry is the install path `verify` reads from the seeded install state; it is read
//! from the recorded argv, and every other word of that argv is still compared.
//!
//! Each comparison is proved able to fail: a case with two words swapped, or a different abort id, must be refused.

use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_nile::command::{NileCommand, Secret};
use gamelib_nile::testing::{
    assert_floor, expected_abort_id, golden_cases, golden_dir, manifest_of,
};
use serde_json::{json, Value};

/// The folder the replayed updates name.
const UPDATE_FOLDER: &str = "/games/Oracle";

/// The recording with the one word pair the TS left out: `update` names the game's folder (`--path`), because nile otherwise
/// updates its default folder (quick 261228-8i2). Every other recorded word is compared as it is.
fn with_update_folder(case: &Value) -> Value {
    let mut case = case.clone();
    if case["entry"] == "NileGame.update" {
        let words = case["runnerCalls"][0]["commandParts"]
            .as_array_mut()
            .expect("commandParts");
        assert_eq!(words[0], "update");
        words.splice(1..1, [json!("--path"), json!(UPDATE_FOLDER)]);
    }
    case
}

fn text(value: &Value, key: &str, name: &str) -> String {
    value[key]
        .as_str()
        .unwrap_or_else(|| panic!("{name}: input.{key} is missing or not text"))
        .to_string()
}

fn workers(input: &Value) -> Option<u32> {
    input["maxWorkers"].as_u64().map(|n| n as u32)
}

/// The command a case's `entry` and `input` name. `recorded` is the recorded argv, read only for `verify`'s path.
fn command_of(name: &str, case: &Value, recorded: &[String]) -> NileCommand {
    let input = &case["input"];
    let entry = case["entry"].as_str().unwrap_or("");
    let app = || text(input, "appName", name);
    match entry {
        "getNileVersion" => NileCommand::Version,
        "NileLibraryManager.refresh" => NileCommand::LibrarySync,
        "NileLibraryManager.listUpdateableGames" => NileCommand::ListUpdates,
        "NileLibraryManager.getInstallInfo" => NileCommand::InstallInfo { app: app() },
        "NileGame.install" => NileCommand::Install {
            base_path: text(input, "path", name),
            max_workers: workers(input),
            app: app(),
        },
        "NileGame.importGame" => NileCommand::Import {
            path: text(input, "folderPath", name),
            app: app(),
        },
        "NileGame.repair" => NileCommand::Verify {
            path: recorded
                .get(2)
                .unwrap_or_else(|| panic!("{name}: verify records no path"))
                .clone(),
            app: app(),
        },
        "NileGame.uninstall" => NileCommand::Uninstall { app: app() },
        "NileGame.update" => NileCommand::Update {
            path: UPDATE_FOLDER.to_string(),
            max_workers: workers(input),
            app: app(),
        },
        "NileUser.getLoginData" => NileCommand::LoginData,
        "NileUser.login" => NileCommand::Register {
            code: Secret::new(text(input, "code", name)),
            code_verifier: Secret::new(text(input, "code_verifier", name)),
            serial: Secret::new(text(input, "serial", name)),
            client_id: Secret::new(text(input, "client_id", name)),
        },
        "NileUser.logout" => NileCommand::Logout,
        other => panic!("{name}: no NileCommand for entry `{other}`"),
    }
}

fn words(call: &Value, name: &str) -> Vec<String> {
    call["commandParts"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: no commandParts"))
        .iter()
        .map(|w| {
            w.as_str()
                .unwrap_or_else(|| panic!("{name}: a word is not text"))
                .to_string()
        })
        .collect()
}

/// One case: build, compare. An `Err` names the case and what differs.
fn replay(name: &str, case: &Value) -> Result<(), String> {
    let call = case["runnerCalls"]
        .get(0)
        .ok_or_else(|| format!("{name}: records no runner call"))?;
    let recorded = words(call, name);
    let command = command_of(name, case, &recorded);

    let built = command.argv();
    if built != recorded {
        return Err(format!("{name}: argv {built:?}, recorded {recorded:?}"));
    }
    let abort = expected_abort_id(call).as_str().map(str::to_string);
    if Some(command.abort_id()) != abort {
        return Err(format!(
            "{name}: abort id {:?}, recorded {abort:?}",
            command.abort_id()
        ));
    }
    let prefix = call["logMessagePrefix"].as_str().map(str::to_string);
    if command.log_prefix() != prefix {
        return Err(format!(
            "{name}: log prefix {:?}, recorded {prefix:?}",
            command.log_prefix()
        ));
    }
    let sanitizer = match call["logSanitizer"].as_str() {
        None => None,
        Some("nileAuth") => Some(LogSanitizer::NileAuth),
        Some(other) => return Err(format!("{name}: unknown sanitizer `{other}`")),
    };
    if command.sanitizer() != sanitizer {
        return Err(format!(
            "{name}: sanitizer {:?}, recorded {sanitizer:?}",
            command.sanitizer()
        ));
    }
    let observed = call["observe"].as_bool().unwrap_or(false);
    if command.observes() != observed {
        return Err(format!(
            "{name}: observes {}, recorded {observed}",
            command.observes()
        ));
    }
    if call["runner"]["logPrefix"] != "Nile" || call["runner"]["name"] != "nile" {
        return Err(format!("{name}: not the nile runner"));
    }
    Ok(())
}

#[test]
fn every_golden_runner_argv_is_built_by_the_typed_command() {
    let cases = golden_cases("runner");
    let (count, floor) = manifest_of(&golden_dir("runner"));
    assert_eq!(cases.len(), count, "MANIFEST count is not the case count");
    let mut compared = 0;
    for (name, case) in &cases {
        replay(name, &with_update_folder(case)).unwrap_or_else(|e| panic!("{e}"));
        compared += 1;
    }
    assert_floor("runner argv", compared, floor);
}

#[test]
fn every_command_the_typescript_sends_has_a_golden() {
    // The 14 call sites the TS has; each must appear on all three platforms.
    let cases = golden_cases("runner");
    let mut entries: Vec<&str> = cases
        .iter()
        .map(|(_, c)| c["entry"].as_str().unwrap_or(""))
        .collect();
    entries.sort_unstable();
    entries.dedup();
    assert_eq!(entries.len(), 12, "entries: {entries:?}");
    for variant in [
        "install--",
        "install-max-workers--",
        "update--",
        "update-max-workers--",
        "verify--",
        "import--",
        "uninstall--",
        "install-info--",
        "list-updates--",
        "library-sync--",
        "login-data--",
        "register--",
        "logout--",
        "version--",
    ] {
        for platform in ["darwin", "linux", "win32"] {
            let id = format!("{variant}{platform}");
            assert!(cases.iter().any(|(n, _)| *n == id), "no golden {id}");
        }
    }
}

#[test]
fn a_swapped_pair_of_words_is_refused() {
    let cases = golden_cases("runner");
    let (name, case) = cases
        .iter()
        .find(|(n, _)| n == "install-max-workers--darwin")
        .expect("install-max-workers--darwin");
    let mut broken = case.clone();
    let parts = broken["runnerCalls"][0]["commandParts"]
        .as_array_mut()
        .expect("commandParts");
    parts.swap(1, 3);
    let err = replay(name, &broken).expect_err("a swapped argv must not replay");
    assert!(err.contains("argv"), "{err}");
}

#[test]
fn a_wrong_abort_id_prefix_sanitizer_or_observe_flag_is_refused() {
    let cases = golden_cases("runner");
    let pick = |id: &str| {
        cases
            .iter()
            .find(|(n, _)| n == id)
            .unwrap_or_else(|| panic!("{id}"))
    };
    let (name, case) = pick("install--linux");
    let mut broken = case.clone();
    broken["runnerCalls"][0]["abortId"] = Value::from("someone-else");
    assert!(replay(name, &broken).unwrap_err().contains("abort id"));
    let mut broken = case.clone();
    broken["runnerCalls"][0]["logMessagePrefix"] = Value::from("Installing nothing");
    assert!(replay(name, &broken).unwrap_err().contains("log prefix"));
    let mut broken = case.clone();
    broken["runnerCalls"][0]["observe"] = Value::Bool(false);
    assert!(replay(name, &broken).unwrap_err().contains("observes"));

    let (name, case) = pick("login-data--win32");
    let mut broken = case.clone();
    broken["runnerCalls"][0]
        .as_object_mut()
        .expect("call")
        .remove("logSanitizer");
    assert!(replay(name, &broken).unwrap_err().contains("sanitizer"));
}

#[test]
fn a_zero_worker_count_adds_no_words_like_the_typescript_truthiness() {
    let with = |n: Option<u32>| {
        NileCommand::Install {
            base_path: "/g".to_string(),
            max_workers: n,
            app: "a".to_string(),
        }
        .argv()
    };
    assert_eq!(with(Some(0)), with(None));
    assert_eq!(with(Some(0)), ["install", "--base-path", "/g", "a"]);
}

#[test]
fn a_secret_never_prints() {
    let command = NileCommand::Register {
        code: Secret::new("code-0001"),
        code_verifier: Secret::new("verifier-0001"),
        serial: Secret::new("serial-0001"),
        client_id: Secret::new("client-0001"),
    };
    let shown = format!("{command:?}");
    for secret in ["code-0001", "verifier-0001", "serial-0001", "client-0001"] {
        assert!(!shown.contains(secret), "{shown}");
    }
    assert!(shown.contains("<redacted>"));
}
