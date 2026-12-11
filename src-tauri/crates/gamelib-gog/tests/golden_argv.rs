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

use gamelib_gog::command::{
    Dlcs, DownloadArgs, GogdlCommand, InfoArgs, LaunchArgv, RedistArgs, RepairArgs, SaveSyncArgs,
    SaveSyncFlag, Secret, UpdateArgs,
};
use gamelib_gog::testing::{
    assert_floor, fixtures_root, golden_cases, golden_cases_in, golden_dir, manifest_of,
};
use serde_json::Value;
use std::collections::HashMap;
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

/// What a subcommand's words are: how many positionals, which flags take a value, which are bare switches.
struct Spec {
    positionals: usize,
    valued: &'static [&'static str],
    switches: &'static [&'static str],
    /// A word prefix that is a flag and its value in one word (`-b=1000`).
    joined: Option<&'static str>,
}

fn spec(subcommand: &str) -> Option<Spec> {
    const SWITCHES: &[&str] = &["--skip-dlcs", "--with-dlcs"];
    Some(match subcommand {
        "auth" => Spec {
            positionals: 0,
            valued: &["--code"],
            switches: &[],
            joined: None,
        },
        "info" => Spec {
            positionals: 1,
            valued: &["--os", "--branch", "--build", "--password"],
            switches: &[],
            joined: None,
        },
        "import" => Spec {
            positionals: 1,
            valued: &[],
            switches: &[],
            joined: None,
        },
        "download" => Spec {
            positionals: 1,
            valued: &[
                "--platform",
                "--path",
                "--support",
                "--dlcs",
                "--lang",
                "--build",
                "--branch",
                "--max-workers",
                "--password",
            ],
            switches: SWITCHES,
            joined: None,
        },
        "repair" => Spec {
            positionals: 1,
            valued: &[
                "--platform",
                "--path",
                "--support",
                "--lang",
                "--max-workers",
                "--password",
            ],
            switches: SWITCHES,
            joined: Some("-b="),
        },
        "update" => Spec {
            positionals: 1,
            valued: &[
                "--platform",
                "--path",
                "--support",
                "--lang",
                "--dlcs",
                "--max-workers",
                "--build",
                "--branch",
                "--password",
            ],
            switches: SWITCHES,
            joined: None,
        },
        "save-sync" => Spec {
            positionals: 2,
            valued: &["--os", "--ts", "--name"],
            switches: &[
                "--skip-upload",
                "--skip-download",
                "--force-upload",
                "--force-download",
            ],
            joined: None,
        },
        "redist" => Spec {
            positionals: 0,
            valued: &["--ids", "--path", "--max-workers"],
            switches: &[],
            joined: None,
        },
        _ => return None,
    })
}

/// A call read back without its order.
#[derive(Default)]
struct Decoded {
    positionals: Vec<String>,
    values: HashMap<String, String>,
    switches: Vec<String>,
    joined: Option<String>,
}

impl Decoded {
    fn value(&self, flag: &str) -> Result<String, String> {
        self.values
            .get(flag)
            .cloned()
            .ok_or_else(|| format!("no {flag}"))
    }

    fn optional(&self, flag: &str) -> Option<String> {
        self.values.get(flag).cloned()
    }

    fn secret(&self, flag: &str) -> Option<Secret> {
        self.values.get(flag).map(|v| Secret::new(v.clone()))
    }

    fn workers(&self) -> Result<Option<f64>, String> {
        self.values
            .get("--max-workers")
            .map(|n| n.parse::<f64>().map_err(|_| format!("--max-workers {n}")))
            .transpose()
    }

    fn has(&self, switch: &str) -> bool {
        self.switches.iter().any(|s| s == switch)
    }
}

/// Reads the words after the subcommand by the spec. Failing words name the case and the index in the whole tail.
fn read_words(name: &str, tail: &[String], spec: &Spec) -> Result<Decoded, String> {
    let mut decoded = Decoded::default();
    let mut at = 1;
    while at < tail.len() {
        let word = tail[at].as_str();
        let here = |what: &str| format!("{name}: word {at} {word:?}: {what}");
        if decoded.positionals.len() < spec.positionals && !word.starts_with('-') {
            decoded.positionals.push(word.to_string());
        } else if spec.valued.contains(&word) {
            let value = tail
                .get(at + 1)
                .ok_or_else(|| here("a flag with no value"))?;
            if decoded
                .values
                .insert(word.to_string(), value.clone())
                .is_some()
            {
                return Err(here("a flag given twice"));
            }
            at += 1;
        } else if spec.switches.contains(&word) {
            if decoded.has(word) {
                return Err(here("a switch given twice"));
            }
            decoded.switches.push(word.to_string());
        } else if let Some(rest) = spec.joined.and_then(|p| word.strip_prefix(p)) {
            if decoded.joined.replace(rest.to_string()).is_some() {
                return Err(here("a joined flag given twice"));
            }
        } else {
            return Err(here("an unknown word"));
        }
        at += 1;
    }
    if decoded.positionals.len() != spec.positionals {
        return Err(format!(
            "{name}: {} positionals of {}",
            decoded.positionals.len(),
            spec.positionals
        ));
    }
    Ok(decoded)
}

/// The command a recorded tail (the words after `--auth-config-path <auth.json>`) stands for.
fn decode(name: &str, tail: &[String]) -> Result<GogdlCommand, String> {
    let first = tail.first().ok_or_else(|| format!("{name}: no words"))?;
    if first == "--version" {
        return if tail.len() == 1 {
            Ok(GogdlCommand::Version)
        } else {
            Err(format!("{name}: word 1: a word after --version"))
        };
    }
    let spec =
        spec(first).ok_or_else(|| format!("{name}: word 0 {first:?}: no such subcommand"))?;
    let d = read_words(name, tail, &spec).map_err(|e| format!("{e} (in {first})"))?;
    let dlcs_of = |d: &Decoded| -> Vec<String> {
        d.optional("--dlcs")
            .map(|ids| ids.split(',').map(str::to_string).collect())
            .unwrap_or_default()
    };
    let one_switch = |d: &Decoded| -> Result<bool, String> {
        match (d.has("--with-dlcs"), d.has("--skip-dlcs")) {
            (true, false) => Ok(true),
            (false, true) => Ok(false),
            _ => Err(format!(
                "{name}: not exactly one of --with-dlcs and --skip-dlcs"
            )),
        }
    };
    Ok(match first.as_str() {
        "auth" => match d.optional("--code") {
            Some(code) => GogdlCommand::AuthCode {
                code: Secret::new(code),
            },
            None => GogdlCommand::Auth,
        },
        "info" => GogdlCommand::Info(InfoArgs {
            app: d.positionals[0].clone(),
            os: d.value("--os")?,
            branch: d.optional("--branch"),
            build: d.optional("--build"),
            password: d.secret("--password"),
        }),
        "import" => GogdlCommand::Import {
            folder: d.positionals[0].clone(),
        },
        "download" => {
            let with = one_switch(&d)?;
            let ids = dlcs_of(&d);
            if with != d.values.contains_key("--dlcs") {
                return Err(format!("{name}: --dlcs does not match the DLC switch"));
            }
            GogdlCommand::Download(DownloadArgs {
                app: d.positionals[0].clone(),
                platform: d.value("--platform")?,
                path: d.value("--path")?,
                support: d.value("--support")?,
                dlcs: if with { Dlcs::With(ids) } else { Dlcs::Skip },
                lang: d.value("--lang")?,
                build: d.optional("--build"),
                branch: d.optional("--branch"),
                max_workers: d.workers()?,
                password: d.secret("--password"),
            })
        }
        "repair" => GogdlCommand::Repair(RepairArgs {
            app: d.positionals[0].clone(),
            platform: d.value("--platform")?,
            path: d.value("--path")?,
            support: d.value("--support")?,
            with_dlcs: one_switch(&d)?,
            lang: d.value("--lang")?,
            build_id: d.joined.clone().ok_or_else(|| format!("{name}: no -b="))?,
            max_workers: d.workers()?,
            password: d.secret("--password"),
        }),
        "update" => GogdlCommand::Update(UpdateArgs {
            app: d.positionals[0].clone(),
            platform: d.value("--platform")?,
            path: d.value("--path")?,
            support: d.value("--support")?,
            with_dlcs: one_switch(&d)?,
            lang: d.value("--lang")?,
            dlcs: dlcs_of(&d),
            max_workers: d.workers()?,
            build: d.optional("--build"),
            branch: d.optional("--branch"),
            password: d.secret("--password"),
        }),
        "save-sync" => {
            let flag = match d.switches.as_slice() {
                [] => None,
                [one] => SaveSyncFlag::from_word(one),
                _ => return Err(format!("{name}: two direction words")),
            };
            GogdlCommand::SaveSync(SaveSyncArgs {
                location: d.positionals[0].clone(),
                app: d.positionals[1].clone(),
                os: d.value("--os")?,
                ts: d.value("--ts")?,
                name: d.value("--name")?,
                flag,
            })
        }
        "redist" => GogdlCommand::Redist(RedistArgs {
            ids: d.value("--ids")?.split(',').map(str::to_string).collect(),
            path: d.value("--path")?,
            max_workers: d.workers()?,
        }),
        other => return Err(format!("{name}: {other} has no decoder")),
    })
}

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
