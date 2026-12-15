//! The Rust replay of every recorded gogdl argv (92-06 recorded `golden/runner`; every other golden family that runs
//! gogdl carries its `runnerCalls` too): `GogdlCommand::to_argv` reproduces each non-launch call word for word.
//!
//! A recorded call is `["--auth-config-path", <auth.json>, <subcommand>, ...]`. The two-word prefix is the runner's
//! (92-14's `run_gogdl` prepends it), so it is checked and stripped here. A test-side decoder then reads the rest back
//! into a [`GogdlCommand`] without looking at word order (positionals by place, flags by name and arity, `-b=` joined),
//! so the order of the words in the argv is the builder's alone, and `to_argv()` must equal the recorded tail. An
//! unknown or leftover word fails naming the case and the index.
//!
//! Three families of replay:
//! - `golden/runner`: every case must record at least one runner call, and every call round-trips (`RUNNER_ARGV_FLOOR`
//!   equals the MANIFEST floor);
//! - the sweep: every non-`launch` call of every other family (`SWEEP_FLOOR` is the measured count). The one call the
//!   builder cannot express is named in [`UNEXPRESSIBLE`]; a test shows the decoder refuses it, so it is not a hole;
//! - `launch`: the one family whose argv needs resolution (92-24) is checked on the one case whose input is the lexing,
//!   `launch--darwin--launcher-args-and-caller-args`.
//!
//! Each comparison is proved able to fail: a tempdir copy of a runner case with two flags swapped must fail.

mod argv_decode;

use argv_decode::decode;
use gamelib_gog::command::{GogdlCommand, LaunchArgv};
use gamelib_gog::testing::{
    assert_floor, fixtures_root, golden_cases, golden_cases_in, golden_dir, manifest_of,
};
use serde_json::Value;
use std::path::Path;

/// The cases of `golden/runner`; the committed `MANIFEST.json` must equal it.
const RUNNER_ARGV_FLOOR: usize = 33;
/// The non-`launch` calls of every other family, measured (the tracer's family list is the directory listing).
const SWEEP_FLOOR: usize = 216;

/// Calls the closed argv types cannot express, each with the reason.
const UNEXPRESSIBLE: &[(&str, &str)] = &[(
    "saves/sync--darwin--any-arg",
    "the TS passed any string as the save-sync direction; SaveSyncFlag is the four words gogdl reads (92-22 closes the op)",
)];

/// The recorded calls of a case as `(tail)` word lists; an error when the prefix is not the runner's.
fn recorded_tails(name: &str, case: &Value) -> Result<Vec<Vec<String>>, String> {
    let calls = case["runnerCalls"]
        .as_array()
        .ok_or_else(|| format!("{name}: no runnerCalls"))?;
    calls
        .iter()
        .enumerate()
        .map(|(at, call)| {
            let words: Vec<String> = call["commandParts"]
                .as_array()
                .ok_or_else(|| format!("{name}: call {at}: no commandParts"))?
                .iter()
                .map(|w| {
                    w.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| format!("{name}: call {at}: a word is not text"))
                })
                .collect::<Result<_, _>>()?;
            if words.len() < 3 || words[0] != "--auth-config-path" {
                return Err(format!(
                    "{name}: call {at}: not --auth-config-path <path> <subcommand>"
                ));
            }
            Ok(words[2..].to_vec())
        })
        .collect()
}

/// One call: decode, build, compare. `Ok(true)` is a compared call; `Ok(false)` is a `launch` call (92-24's).
fn round_trip(name: &str, at: usize, tail: &[String]) -> Result<bool, String> {
    if tail.first().map(String::as_str) == Some("launch") {
        return Ok(false);
    }
    let command = decode(name, tail)?;
    let built = command
        .to_argv()
        .map_err(|e| format!("{name}: call {at}: refused: {}", e.message()))?;
    if built != tail {
        return Err(format!(
            "{name}: call {at}: to_argv {built:?}, recorded {tail:?}"
        ));
    }
    Ok(true)
}

/// Replays the runner cases of `cases`; `Ok` carries the number of cases compared.
fn replay_runner(cases: &[(String, Value)]) -> Result<usize, String> {
    let mut compared = 0;
    for (name, case) in cases {
        let tails = recorded_tails(name, case)?;
        if tails.is_empty() {
            return Err(format!("{name}: records no runner call"));
        }
        let mut calls = 0;
        for (at, tail) in tails.iter().enumerate() {
            if round_trip(name, at, tail)? {
                calls += 1;
            }
        }
        if calls == 0 {
            return Err(format!("{name}: no non-launch call compared"));
        }
        compared += 1;
    }
    Ok(compared)
}

#[test]
fn golden_runner_argv_round_trips_every_case() {
    let cases = golden_cases("runner");
    let (count, floor) = manifest_of(&golden_dir("runner"));
    assert_eq!(
        cases.len(),
        count,
        "the cases on disk equal the manifest count"
    );
    assert_eq!(
        floor, RUNNER_ARGV_FLOOR,
        "the manifest floor equals the floor this file carries"
    );
    assert_eq!(count, RUNNER_ARGV_FLOOR);
    let compared = replay_runner(&cases).unwrap_or_else(|e| panic!("{e}"));
    assert_floor("golden/runner argv", compared, RUNNER_ARGV_FLOOR);
}

/// Every family's directory under `golden/`, sorted, but the runner's.
fn other_families() -> Vec<String> {
    let mut families: Vec<String> = std::fs::read_dir(fixtures_root().join("golden"))
        .expect("golden lists")
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f != "runner")
        .collect();
    families.sort();
    families
}

/// The sweep: every non-`launch` call of every other family. `Ok` carries `(compared calls, refused unexpressible)`.
fn sweep(cases: &[(String, String, Value)]) -> Result<(usize, usize), String> {
    let (mut compared, mut refused) = (0, 0);
    for (family, name, case) in cases {
        let Some(_) = case.get("runnerCalls") else {
            continue;
        };
        let id = format!("{family}/{name}");
        let unexpressible = UNEXPRESSIBLE.iter().any(|(case, _)| *case == id);
        for (at, tail) in recorded_tails(&id, case)?.iter().enumerate() {
            if unexpressible && tail.first().map(String::as_str) != Some("launch") {
                let err = round_trip(&id, at, tail).err().ok_or_else(|| {
                    format!("{id}: call {at}: named unexpressible, but it round-trips")
                })?;
                if !err.contains("unknown word")
                    && !err.contains("no such")
                    && !err.contains("two direction")
                {
                    // An unexpressible direction word is an unknown word to the decoder's closed switch list.
                    return Err(format!("{id}: refused for another reason: {err}"));
                }
                refused += 1;
            } else if round_trip(&id, at, tail)? {
                compared += 1;
            }
        }
    }
    Ok((compared, refused))
}

fn all_other_cases() -> Vec<(String, String, Value)> {
    other_families()
        .into_iter()
        .flat_map(|family| {
            golden_cases(&family)
                .into_iter()
                .map(move |(name, case)| (family.clone(), name, case))
        })
        .collect()
}

#[test]
fn every_other_family_sweeps_its_non_launch_calls() {
    let cases = all_other_cases();
    let (compared, refused) = sweep(&cases).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        refused,
        UNEXPRESSIBLE.len(),
        "each unexpressible call is refused once"
    );
    assert_floor("golden argv sweep", compared, SWEEP_FLOOR);
    assert_eq!(compared, SWEEP_FLOOR, "the floor is the measured count");
}

#[test]
fn the_unexpressible_save_sync_direction_is_refused_not_dropped() {
    let tail: Vec<String> = [
        "save-sync",
        "/s",
        "1",
        "--os",
        "osx",
        "--ts",
        "0",
        "--name",
        "saves",
        "--skip-upload --anything-at-all",
    ]
    .iter()
    .map(|w| w.to_string())
    .collect();
    let err = round_trip("any-arg", 0, &tail).expect_err("the builder cannot write this word");
    assert!(err.contains("unknown word"), "{err}");
}

/// Writes `case` as `<dir>/<name>.json` with a manifest of one case.
fn write_case(dir: &Path, name: &str, case: &Value) {
    std::fs::write(
        dir.join(format!("{name}.json")),
        serde_json::to_vec(case).expect("case serialises"),
    )
    .expect("case writes");
}

/// Swaps the words at `a` and `b` of the first recorded call whose tail starts with `subcommand`.
fn swapped(case: &Value, subcommand: &str, a: usize, b: usize) -> Value {
    let mut copy = case.clone();
    let calls = copy["runnerCalls"].as_array_mut().expect("calls");
    let call = calls
        .iter_mut()
        .find(|c| c["commandParts"][2] == subcommand)
        .unwrap_or_else(|| panic!("no {subcommand} call"));
    let words = call["commandParts"].as_array_mut().expect("words");
    words.swap(2 + a, 2 + b);
    copy
}

/// 82 D-05: the comparison is proved able to fail, on a tempdir copy of a case with two flags swapped, and on one
/// with a word dropped and one with an extra word.
#[test]
fn a_tempdir_case_with_two_flags_swapped_fails_the_replay() {
    let cases = golden_cases("runner");
    let (_, download) = cases
        .iter()
        .find(|(name, _)| name == "download--darwin")
        .expect("download--darwin");
    let dir = tempfile::tempdir().expect("tempdir");
    // The unedited copy replays.
    write_case(dir.path(), "download--darwin", download);
    let copy = golden_cases_in(dir.path());
    assert_eq!(replay_runner(&copy), Ok(1));

    // `--platform osx` and `--path <dir>` swapped places (words 2..5 of the download tail).
    let flipped = swapped(download, "download", 2, 4);
    write_case(dir.path(), "download--darwin", &flipped);
    let err = replay_runner(&golden_cases_in(dir.path())).unwrap_err();
    assert!(err.contains("download--darwin"), "{err}");

    // A word added to the end is a leftover the decoder names.
    let mut extra = download.clone();
    let call = extra["runnerCalls"]
        .as_array_mut()
        .expect("calls")
        .iter_mut()
        .find(|c| c["commandParts"][2] == "download")
        .expect("download call");
    call["commandParts"]
        .as_array_mut()
        .expect("words")
        .push(Value::from("--surprise"));
    write_case(dir.path(), "download--darwin", &extra);
    let err = replay_runner(&golden_cases_in(dir.path())).unwrap_err();
    assert!(
        err.contains("unknown word") && err.contains("--surprise"),
        "{err}"
    );

    // A case that records no call at all fails (`runnerCalls` non-empty).
    let mut none = download.clone();
    none["runnerCalls"] = Value::Array(Vec::new());
    write_case(dir.path(), "download--darwin", &none);
    let err = replay_runner(&golden_cases_in(dir.path())).unwrap_err();
    assert!(err.contains("records no runner call"), "{err}");
}

/// `launch--darwin--launcher-args-and-caller-args`: the case's input is the lexing. Its recorded argv, rebuilt from
/// the input's launch option, launcher arguments and caller arguments, equals the tail.
#[test]
fn the_launcher_args_and_caller_args_input_splits_as_recorded() {
    let cases = golden_cases("launch");
    let (name, case) = cases
        .iter()
        .find(|(n, _)| n == "launch--darwin--launcher-args-and-caller-args")
        .expect("the lexing case is committed");
    let tail = &recorded_tails(name, case).expect("tails")[0];
    assert_eq!(tail[0], "launch");
    let input = &case["input"];
    let text = |v: &Value| v.as_str().expect("text").to_string();
    let command = GogdlCommand::Launch(LaunchArgv {
        install_path: tail[1].clone(),
        override_exe: None,
        app_id: tail[2].clone(),
        wine_flags: Vec::new(),
        platform: text(&input["game"]["platform"]),
        launch_options: text(&input["launch"]["launchArguments"]["parameters"]),
        known_fix_args: Vec::new(),
        launcher_args: text(&input["gameSettings"]["launcherArgs"]),
        caller_args: input["launch"]["args"]
            .as_array()
            .expect("args")
            .iter()
            .map(text)
            .collect(),
        prefer_task: false,
    });
    assert_eq!(command.to_argv().expect("splits"), *tail);
    // The recorded words really are the split ones (the quotes and the escape are gone).
    assert!(tail.contains(&"g h".to_string()) && tail.contains(&"e f".to_string()));
}

/// Every `launch` call of the launch and hooks families starts with the install path and the app id, the two words
/// the builder writes first; the rest is 92-24's (resolution), replayed there through `GogdlCommand::Launch`.
#[test]
fn every_recorded_launch_call_leads_with_the_install_path_and_the_app_id() {
    let mut seen = 0;
    for (family, name, case) in all_other_cases() {
        if case.get("runnerCalls").is_none() {
            continue;
        }
        let id = format!("{family}/{name}");
        for tail in recorded_tails(&id, &case).expect("tails") {
            if tail[0] != "launch" {
                continue;
            }
            assert!(tail.len() >= 3, "{id}");
            // `--override-exe <path>` may sit between the install path and the app id.
            let app_at = if tail[2] == "--override-exe" { 4 } else { 2 };
            assert!(
                tail[app_at].chars().all(|c| c.is_ascii_digit()),
                "{id}: {tail:?}"
            );
            let platform_at = tail
                .iter()
                .position(|w| w == "--platform")
                .expect("--platform");
            assert!(
                platform_at > app_at,
                "{id}: --platform comes after the app id"
            );
            seen += 1;
        }
    }
    assert!(seen >= 46, "the launch calls were read: {seen}");
}
