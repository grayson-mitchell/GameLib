//! The Rust replay of `golden/setup` (92.2-09 recorded it from the real `setup()`, D-13, D-18), through `gamelib_nile::setup`
//! and `gamelib_nile::setup::post_install`: the setup after a download (the wine path on macOS and Linux, the Windows
//! post-install with its retry question), the retry dialog's answers and the pure PowerShell, result and judging functions, in
//! one family count at the floor (60).
//!
//! **What a case compares.** Per case, against the recording: the answer (`result`), the log lines in order, the renderer's
//! messages (`statusUpdates`, `bus`), the sidecar frames the install stall watchdog is fed (`events`), the retry question
//! (`dialogs`), the PowerShell children (`spawnCalls`), the Wine and engine calls (`rust`, `prefixChecks`, `wineCommands`), the
//! writes the nile stores took (`storeWrites`), the files in nile's config folder (`files`), the in-memory library and
//! installed map (`memory`) and the ordered `timeline` of all of it. A pure case is its recorded table recomputed row by row.
//!
//! **The scripted answers** (the dialog button, the PowerShell exit codes, the engine step) are the oracle's
//! (`setup.oracle.test.ts`); the recording holds what each seam delivered, so the cases below give them per case. The wine
//! settings a case runs under are read back from the recorded engine call.
//!
//! **Deltas.** Rust differs from the TS in a few named places (`golden/setup/deltas.json`, each with its reason); a recorded case
//! a delta changes is compared against what Rust does instead, spelled out in [`expected_result`] and [`expected_timeline`]. The
//! DELTAS list holds exactly the keys of the file.
//!
//! A comparison is proved able to fail: a case with one field edited fails naming the case and the field.

mod replay;

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use gamelib_engine::launch::step::SelectKind;
use gamelib_nile::setup::post_install::{
    parse_post_install_result, post_install_action_worked, post_install_powershell_args,
    run_post_install_actions_with_retry, PostInstallAction, PostInstallResult, RetryAnswer,
};
use gamelib_nile::setup::{
    ask_nile_setup_retry, run_nile_windows_post_install, setup, setup_in_launch, SetupError,
    SetupOutcome, StepFailed,
};
use gamelib_nile::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use serde_json::{json, Value};

use replay::*;

/// The recorded cases the replay compares: the whole manifest.
const SETUP_REPLAY_FLOOR: usize = 60;

/// The names `golden/setup/deltas.json` holds: each is where Rust differs from the TypeScript, with its reason.
const DELTAS: &[&str] = &[
    "nile-progress-and-setup-bus-events-are-observer-calls",
    "nile-setup-off-windows-judges-each-program",
    "nile-setup-thrown-text-is-a-fixed-word",
];

/// A case to replay alone while debugging; `None` is every case.
const ONLY: Option<&str> = None;

/// The game folder of the oracle's Windows cases that run against a path of their own.
const FOLDER: &str = "C:\\Games\\Some Game";

fn base_name(name: &str) -> &str {
    name.split("--").next().unwrap_or(name)
}

fn selected(name: &str) -> bool {
    ONLY.map_or(true, |only| only == name)
}

// ---------------------------------------------------------------------------------------------------------
// What the oracle scripted
// ---------------------------------------------------------------------------------------------------------

/// The scripted pieces of one case.
struct Scenario {
    /// The retry question's answers, in order; `None` is a dismissal (a rejected transport).
    answers: Vec<Option<usize>>,
    /// The PowerShell answers of each program, one per run, the last repeating.
    spawns: Vec<(&'static str, Vec<Spawned>)>,
    engine: EngineAnswer,
    wine_ok: bool,
    no_dialogs: bool,
}

const VC: &str = "redist\\vc_redist.x64.exe";
const DX: &str = "redist\\dxsetup.exe";
const HIDDEN: &str = "redist\\quiet.exe";

fn skip_engine() -> EngineAnswer {
    EngineAnswer {
        kind: SelectKind::Skip,
        key: None,
        log_lines: Vec::new(),
        overlay: None,
    }
}

fn scenario(base: &str) -> Scenario {
    let mut s = Scenario {
        answers: Vec::new(),
        spawns: Vec::new(),
        engine: skip_engine(),
        wine_ok: true,
        no_dialogs: false,
    };
    let a_fails_once = vec![ps_exit(5), ps_exit(0)];
    match base {
        // The wine path: the engine step and the Wine check are the case's.
        "setup-wine-engine-use" => {
            s.engine = EngineAnswer {
                kind: SelectKind::Use,
                key: Some(format!("nile:{APP}")),
                log_lines: vec!["synthetic: CrossOver 24 chosen for the setup".to_string()],
                overlay: Some(json!({
                    "wineVersion": {
                        "bin": "/opt/oracle-wine/crossover/bin/wine",
                        "name": "CrossOver 24",
                        "type": "crossover",
                    },
                    "winePrefix": "/opt/oracle-engine-prefix",
                })),
            };
        }
        "setup-wine-engine-refused" => {
            s.engine = EngineAnswer {
                kind: SelectKind::Refused,
                key: Some(format!("nile:{APP}")),
                log_lines: Vec::new(),
                overlay: None,
            };
        }
        "setup-wine-check-fails" => s.wine_ok = false,
        // Windows: every program waited for and judged by its exit code.
        "setup-win32-actions" => {
            s.spawns = vec![
                (VC, vec![ps_exit(0)]),
                (DX, vec![ps_exit(3010)]),
                (HIDDEN, vec![ps_exit(1641)]),
            ];
        }
        "setup-win32-judged" => {
            s.answers = vec![Some(1)];
            s.spawns = vec![
                ("strict.exe", vec![ps_exit(7)]),
                ("listed.exe", vec![ps_exit(7)]),
                ("restart.exe", vec![ps_exit(3010)]),
                ("five.exe", vec![ps_exit(5)]),
            ];
        }
        "setup-win32-invalid-return" => {
            s.answers = vec![Some(2)];
            s.spawns = vec![("a.exe", vec![ps_raw(0, "hello\r\n")])];
        }
        "setup-win32-start-fails" => {
            s.answers = vec![Some(2)];
            s.spawns = vec![(
                "a.exe",
                vec![ps_failure(
                    "This command cannot be run due to the error: The system cannot find the file specified.",
                )],
            )];
        }
        "setup-win32-spawn-rejects" => s.spawns = vec![("a.exe", vec![Spawned::Rejects])],
        "setup-win32-not-waited" => s.spawns = vec![("a.exe", vec![ps_no_process()])],
        "setup-win32-retry-then-ok" => {
            s.answers = vec![Some(0)];
            s.spawns = vec![("a.exe", a_fails_once)];
        }
        "setup-win32-retry-failed-only" => {
            s.answers = vec![Some(0)];
            s.spawns = vec![
                ("a.exe", vec![ps_exit(5), ps_exit(0)]),
                ("b.exe", vec![ps_exit(0)]),
                ("c.exe", vec![ps_exit(7), ps_exit(0)]),
            ];
        }
        "setup-win32-retry-give-up" => {
            s.answers = vec![Some(0), Some(0), Some(2)];
            s.spawns = vec![("a.exe", vec![ps_exit(5)])];
        }
        "setup-win32-keep" => {
            s.answers = vec![Some(1)];
            s.spawns = vec![("a.exe", vec![ps_exit(5)])];
        }
        "setup-win32-closed-dialog" => {
            s.answers = vec![None];
            s.spawns = vec![("a.exe", vec![ps_exit(5)])];
        }
        "setup-win32-watchdog-pause" => {
            s.answers = vec![Some(0)];
            s.spawns = vec![("a.exe", a_fails_once)];
        }
        "retry-loop-all-pass" => {
            s.spawns = vec![
                ("a.exe", vec![ps_exit(0)]),
                ("b.exe", vec![ps_exit(0)]),
                ("c.exe", vec![ps_exit(3010)]),
            ];
        }
        "retry-loop-rounds" => {
            s.spawns = vec![
                ("a.exe", vec![ps_exit(5)]),
                ("b.exe", vec![ps_exit(5), ps_exit(0)]),
                ("c.exe", vec![ps_exit(0)]),
            ];
        }
        // The retry question's own answers.
        "ask-retry-yes" => s.answers = vec![Some(0)],
        "ask-retry-no" => s.answers = vec![Some(1)],
        "ask-retry-closed" => s.answers = vec![Some(2)],
        "ask-retry-unknown-button" => s.answers = vec![Some(7)],
        "ask-retry-rejects" => s.answers = vec![None],
        "ask-retry-no-dialogs" => s.no_dialogs = true,
        _ => {}
    }
    s
}

/// The wine settings the recorded engine call ran under (`gameConfigs.get(appName).config`).
fn stored_settings(case: &Value) -> Value {
    case["rust"][0]["args"][0]["settings"].clone()
}

fn actions_of(case: &Value) -> Vec<PostInstallAction> {
    case["input"]["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| PostInstallAction::from_json(&json_of(entry)))
        .collect()
}

fn actions_named(list: &[(&str, &[&str])]) -> Vec<PostInstallAction> {
    list.iter()
        .map(|(command, args)| {
            PostInstallAction::from_json(&json_of(&json!({ "Command": command, "Args": args })))
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// The pure tables
// ---------------------------------------------------------------------------------------------------------

/// The file test a recorded `pure-args` row names.
fn file_test(description: &str) -> Box<dyn Fn(&str) -> bool + Sync> {
    match description {
        "no path is a file" => Box::new(|_| false),
        "every path is a file" => Box::new(|_| true),
        other => {
            let path = other
                .strip_prefix("only ")
                .and_then(|rest| rest.strip_suffix(" is a file"))
                .unwrap_or_else(|| panic!("a file test of {other:?}"))
                .to_string();
            Box::new(move |candidate| candidate == path)
        }
    }
}

fn pure_args(case: &Value) -> Value {
    let rows = case["result"]["returned"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Value::Array(
        rows.iter()
            .map(|row| {
                let args: Vec<String> = row["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|a| a.as_str().unwrap_or_default().to_string())
                    .collect();
                let test = file_test(row["fileTest"].as_str().unwrap_or_default());
                let argv = post_install_powershell_args(
                    row["command"].as_str().unwrap_or_default(),
                    &args,
                    row["folder"].as_str().unwrap_or_default(),
                    test.as_ref(),
                    row["hidden"] == true,
                );
                let mut out = row.clone();
                out["argv"] = json!(argv);
                out
            })
            .collect(),
    )
}

fn result_json(result: &PostInstallResult) -> Value {
    match result {
        PostInstallResult::Exited(code) => json!({ "kind": "exited", "exitCode": code }),
        PostInstallResult::NotWaited => json!({ "kind": "not-waited" }),
        PostInstallResult::Failed(reason) => json!({ "kind": "failed", "reason": reason }),
    }
}

fn result_of(value: &Value) -> PostInstallResult {
    match value["kind"].as_str() {
        Some("exited") => PostInstallResult::Exited(value["exitCode"].as_i64().unwrap_or_default()),
        Some("not-waited") => PostInstallResult::NotWaited,
        _ => PostInstallResult::Failed(value["reason"].as_str().unwrap_or_default().to_string()),
    }
}

fn pure_parse(case: &Value) -> Value {
    let rows = case["result"]["returned"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Value::Array(
        rows.iter()
            .map(|row| {
                let code = row["code"].as_i64().map(|c| c as i32);
                let parsed = parse_post_install_result(
                    code,
                    row["stdout"].as_str().unwrap_or_default(),
                    row["stderr"].as_str().unwrap_or_default(),
                );
                let mut out = row.clone();
                out["parsed"] = result_json(&parsed);
                out
            })
            .collect(),
    )
}

fn pure_worked(case: &Value) -> Value {
    let rows = case["result"]["returned"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Value::Array(
        rows.iter()
            .map(|row| {
                let valid = row.get("validReturns").map(json_of);
                let worked = post_install_action_worked(&result_of(&row["result"]), valid.as_ref());
                let mut out = row.clone();
                out["worked"] = json!(worked);
                out
            })
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------------------
// What the recording says Rust does, deltas applied
// ---------------------------------------------------------------------------------------------------------

/// The recorded answer. delta `nile-setup-thrown-text-is-a-fixed-word`: where the TS let the rejection of `spawn` propagate
/// with the OS's text (`spawn powershell ENOENT`), Rust answers the fixed word of the failure.
fn expected_result(case: &Value) -> Value {
    if case["result"].get("threw").is_some() {
        return json!({ "threw": "post-install-spawn-failed" });
    }
    case["result"].clone()
}

/// delta `nile-progress-and-setup-bus-events-are-observer-calls`: the TS backend-bus event `gameStatusUpdate` is not sent (the
/// renderer gets the message), and `installAwaitingUser-<app>` is the install observer's awaiting call (the timeline keeps its
/// name).
fn expected_timeline(case: &Value) -> Vec<Value> {
    case["timeline"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry.as_str().unwrap_or_default() != "event gameStatusUpdate")
        .cloned()
        .collect()
}

/// The recorded bus events as the install observer calls Rust makes.
fn expected_awaiting(case: &Value) -> Vec<Value> {
    case["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|event| {
            let name = event["name"].as_str()?;
            let app = name.strip_prefix("installAwaitingUser-")?;
            Some(json!({ "appName": app, "awaiting": event["args"][0] }))
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// One case
// ---------------------------------------------------------------------------------------------------------

fn retry_json(run: gamelib_nile::setup::post_install::RetryRun) -> Value {
    json!({
        "blockingFailures": run.blocking_failures,
        "acceptedFailures": run.accepted_failures,
        "attempts": run.attempts,
    })
}

async fn drive(
    name: &str,
    case: &Value,
    world: &World,
    ports: &gamelib_nile::setup::SetupPorts,
    spawns: &Spawns,
) -> Result<Value, String> {
    let ctx = &world.ctx;
    let entry = case["entry"].as_str().unwrap_or_default();
    match entry {
        "setup" => Ok(match setup(ctx, ports, APP, None).await {
            Ok(outcome) => json!({ "returned": { "blockingFailures": outcome.blocking_failures } }),
            Err(error) => json!({ "threw": error.category() }),
        }),
        "runNileWindowsPostInstall" => {
            let actions = if base_name(name) == "setup-win32-nothing-to-run" {
                Vec::new()
            } else {
                actions_named(&[("a.exe", &["/q"])])
            };
            let outcome =
                run_nile_windows_post_install(ctx, ports, APP, "Some Game", FOLDER, &actions)
                    .await
                    .map_err(|e| e.category().to_string())?;
            Ok(json!({ "returned": { "blockingFailures": outcome.blocking_failures } }))
        }
        "runPostInstallActionsWithRetry" => {
            let actions = actions_of(case);
            let queue: VecDeque<RetryAnswer> = case["input"]["answers"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| match a.as_str() {
                    Some("retry") => RetryAnswer::Retry,
                    Some("keep") => RetryAnswer::Keep,
                    _ => RetryAnswer::Cancel,
                })
                .collect();
            let queue = Mutex::new(queue);
            let run = run_post_install_actions_with_retry(
                ctx,
                spawns,
                &actions,
                FOLDER,
                &|_: &str| false,
                || {
                    let answer = queue
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or(RetryAnswer::Cancel);
                    std::future::ready(answer)
                },
            )
            .await
            .map_err(|e| e.to_string())?;
            Ok(json!({ "returned": retry_json(run) }))
        }
        "askNileSetupRetry" => {
            let answer = ask_nile_setup_retry(ctx, "Tom & Jerry").await;
            Ok(json!({
                "returned": match answer {
                    RetryAnswer::Retry => "retry",
                    RetryAnswer::Keep => "keep",
                    RetryAnswer::Cancel => "cancel",
                }
            }))
        }
        "postInstallPowerShellArgs" => Ok(json!({ "returned": pure_args(case) })),
        "parsePostInstallResult" => Ok(json!({ "returned": pure_parse(case) })),
        "postInstallActionWorked" => Ok(json!({ "returned": pure_worked(case) })),
        other => Err(format!("{name}: an entry of {other:?}")),
    }
}

async fn replay_case(name: &str, case: &Value) -> Result<(), String> {
    let scenario = scenario(base_name(name));
    let world = world(
        name,
        case,
        Script {
            replies: Vec::new(),
            answers: scenario.answers.clone(),
            max_workers: None,
            no_dialogs: scenario.no_dialogs,
        },
    )?;
    let spawns = Arc::new(Spawns::new(world.recorder.clone(), scenario.spawns.clone()));
    let steps = Arc::new(
        Steps::new(
            stored_settings(case),
            scenario.engine.clone(),
            scenario.wine_ok,
        )
        .on_timeline(world.recorder.clone()),
    );
    let ports = ports(steps.clone(), spawns.clone());

    let before = snapshot_files(&world.ctx.paths.nile_config);
    let answer = drive(name, case, &world, &ports, &spawns).await?;
    settle(&world.ctx);

    same_case(
        name,
        "result",
        world.roots.normalise_value(&answer),
        expected_result(case),
    )?;

    let log: Vec<Value> = world
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|line| json!(world.roots.normalise(line)))
        .collect();
    same_case(name, "log", Value::Array(log), case["log"].clone())?;

    // The renderer's messages and the sidecar's frames.
    same_case(
        name,
        "statusUpdates",
        Value::Array(world.recorder.frontend_on("gameStatusUpdate")),
        case["statusUpdates"].clone(),
    )?;
    same_case(
        name,
        "progress",
        Value::Array(world.recorder.frontend_on("progressUpdate")),
        case["progress"].clone(),
    )?;
    let bus: Vec<Value> = world
        .recorder
        .frontend
        .lock()
        .unwrap()
        .iter()
        .filter(|(channel, _)| channel != "progressUpdate" && channel != "gameStatusUpdate")
        .map(|(channel, args)| json!({ "channel": channel, "args": args }))
        .collect();
    same_case(name, "bus", Value::Array(bus), case["bus"].clone())?;
    same_case(
        name,
        "events.installAwaitingUser",
        Value::Array(world.recorder.observed_awaiting.lock().unwrap().clone()),
        Value::Array(expected_awaiting(case)),
    )?;

    // The retry question and the PowerShell children.
    let asked: Vec<Value> = world
        .dialogs
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|(title, message, buttons)| json!({ "title": title, "message": message, "buttons": buttons }))
        .collect();
    let recorded_dialogs: Vec<Value> = case["dialogs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| json!({ "title": d["title"], "message": d["message"], "buttons": d["buttons"] }))
        .collect();
    same_case(
        name,
        "dialogs",
        Value::Array(asked),
        Value::Array(recorded_dialogs),
    )?;
    let spawned: Vec<Value> = spawns
        .calls
        .lock()
        .unwrap()
        .iter()
        .map(|(argv, cwd)| {
            json!({
                "command": "powershell",
                "argv": argv,
                "options": { "cwd": cwd, "windowsHide": true },
            })
        })
        .collect();
    same_case(
        name,
        "spawnCalls",
        world.roots.normalise_value(&Value::Array(spawned)),
        case["spawnCalls"].clone(),
    )?;

    // The Wine and engine side.
    same_case(
        name,
        "rust",
        world
            .roots
            .normalise_value(&Value::Array(steps.rust.lock().unwrap().clone())),
        case["rust"].clone(),
    )?;
    same_case(
        name,
        "prefixChecks",
        world
            .roots
            .normalise_value(&Value::Array(steps.prefix_checks.lock().unwrap().clone())),
        case["prefixChecks"].clone(),
    )?;
    same_case(
        name,
        "wineCommands",
        world
            .roots
            .normalise_value(&Value::Array(steps.wine_commands.lock().unwrap().clone())),
        case["wineCommands"].clone(),
    )?;

    // The stores and the files.
    same_case(
        name,
        "storeWrites",
        Value::Array(writes_of(&world)),
        Value::Array(recorded_writes(
            case,
            &world.roots.normalise_value(&world.seeded_library),
        )),
    )?;
    let after = snapshot_files(&world.ctx.paths.nile_config);
    let (written, removed) = files_between(&world.roots, &before, &after);
    let (recorded_written, recorded_removed) = recorded_files(&world.roots, case);
    same_case(name, "files.filesWritten", written, recorded_written)?;
    same_case(name, "files.filesRemoved", removed, recorded_removed)?;
    let library_entries: Vec<Value> = gamelib_nile::library::entries(&world.ctx)
        .iter()
        .map(|e| e.to_value())
        .filter(|e| e["app_name"] == APP)
        .collect();
    let installed: Vec<Value> = gamelib_nile::library::installed_records(&world.ctx)
        .iter()
        .map(|e| e.to_value())
        .collect();
    same_case(
        name,
        "memory",
        world
            .roots
            .normalise_value(&json!({ "library": library_entries, "installed": installed })),
        case["memory"].clone(),
    )?;

    // The timeline of all of it, in order.
    let timeline: Vec<Value> = world
        .recorder
        .timeline
        .lock()
        .unwrap()
        .iter()
        .map(|entry| json!(entry))
        .collect();
    same_case(
        name,
        "timeline",
        world.roots.normalise_value(&Value::Array(timeline)),
        Value::Array(expected_timeline(case)),
    )?;
    Ok(())
}

async fn replay_cases(cases: &[(String, Value)]) -> Result<usize, String> {
    let mut compared = 0;
    for (name, case) in cases {
        if !selected(name) {
            continue;
        }
        replay_case(name, case).await?;
        compared += 1;
    }
    Ok(compared)
}

// ---------------------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------------------

#[test]
fn the_manifest_counts_the_cases_on_disk() {
    let dir = golden_dir("setup");
    let (count, floor) = manifest_of(&dir);
    assert_eq!(count, golden_cases("setup").len());
    assert_eq!(count, floor);
    assert_eq!(count, SETUP_REPLAY_FLOOR);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn golden_setup_replays_every_case_in_one_family_at_the_floor() {
    let cases = golden_cases("setup");
    let compared = replay_cases(&cases).await.unwrap_or_else(|e| panic!("{e}"));
    let floor = if ONLY.is_some() {
        1
    } else {
        SETUP_REPLAY_FLOOR
    };
    assert_floor("golden/setup replay", compared, floor);
}

// ---------------------------------------------------------------------------------------------------------
// The setup inside a launch (G-92.2-2)
// ---------------------------------------------------------------------------------------------------------

/// `setup_in_launch` over the world of the recorded case `name`, handed the CrossOver 24 overlay of the `use` scenario as the
/// launch's settings. The Steps double records every engine and Wine-check channel in `rust`, so an empty `rust` is no engine
/// step, no settings lookup, no Wine check and no engine end. The PostInstall programs are compared with what the recorded
/// `use` case ran on that overlay.
async fn run_inside_a_launch(name: &str) {
    let cases = golden_cases("setup");
    let case = case_named(&cases, name);
    let recorded = case_named(&cases, "setup-wine-engine-use--darwin");
    let launch_settings = scenario("setup-wine-engine-use")
        .engine
        .overlay
        .expect("the use scenario has an overlay");

    let case_scenario = scenario(base_name(name));
    let world = world(
        name,
        case,
        Script {
            replies: Vec::new(),
            answers: Vec::new(),
            max_workers: None,
            no_dialogs: false,
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let spawns = Arc::new(Spawns::new(world.recorder.clone(), Vec::new()));
    let steps = Arc::new(
        Steps::new(
            stored_settings(case),
            case_scenario.engine,
            case_scenario.wine_ok,
        )
        .on_timeline(world.recorder.clone()),
    );
    let ports = ports(steps.clone(), spawns);

    let outcome = setup_in_launch(&world.ctx, &ports, APP, None, &launch_settings)
        .await
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    settle(&world.ctx);

    assert_eq!(
        json!({ "returned": { "blockingFailures": outcome.blocking_failures } }),
        recorded["result"],
        "{name}: the outcome"
    );
    assert_eq!(
        *steps.rust.lock().unwrap(),
        Vec::<Value>::new(),
        "{name}: no engine step, no Wine check and no engine end"
    );
    assert_eq!(
        world
            .roots
            .normalise_value(&Value::Array(steps.wine_commands.lock().unwrap().clone())),
        recorded["wineCommands"],
        "{name}: the programs run on the launch's wine"
    );
    let log = world.recorder.lines.lock().unwrap().join("\n");
    assert!(
        !log.contains("Setup: no usable engine") && !log.contains("Engine: "),
        "{name}: {log}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_setup_inside_a_launch_asks_no_engine_step_and_releases_no_engine() {
    run_inside_a_launch("setup-wine-engine-use--darwin").await;
}

/// The engine the launch selected is the one used: a step that would refuse is never asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_setup_inside_a_launch_runs_its_programs_where_an_engine_step_would_refuse() {
    run_inside_a_launch("setup-wine-engine-refused--darwin").await;
}

// ---------------------------------------------------------------------------------------------------------
// The programs' exits off Windows (WR-27)
// ---------------------------------------------------------------------------------------------------------

/// The first program of `setup-wine-actions--darwin`.
const FIRST_PROGRAM: &str = "redist\\vc_redist.x64.exe";

/// What a setup inside a launch answered, how many programs it ran and the lines it logged about an unfinished one.
struct Judged {
    outcome: Result<SetupOutcome, SetupError>,
    ran: usize,
    unfinished: Vec<String>,
}

/// `setup_in_launch` over the world of `setup-wine-actions--darwin`, its first program answering `answer`: what the Wine seam
/// delivers off Windows.
async fn judge_first_program(answer: Result<i32, StepFailed>) -> Judged {
    let name = "setup-wine-actions--darwin";
    let cases = golden_cases("setup");
    let case = case_named(&cases, name);
    let launch_settings = scenario("setup-wine-engine-use")
        .engine
        .overlay
        .expect("the use scenario has an overlay");
    let world = world(
        name,
        case,
        Script {
            replies: Vec::new(),
            answers: Vec::new(),
            max_workers: None,
            no_dialogs: false,
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let spawns = Arc::new(Spawns::new(world.recorder.clone(), Vec::new()));
    let steps = Arc::new(
        Steps::new(stored_settings(case), skip_engine(), true).answering(FIRST_PROGRAM, answer),
    );
    let ports = ports(steps.clone(), spawns);

    let outcome = setup_in_launch(&world.ctx, &ports, APP, None, &launch_settings).await;
    settle(&world.ctx);

    let ran = steps.wine_commands.lock().unwrap().len();
    assert_eq!(
        ran,
        case["wineCommands"].as_array().map_or(0, Vec::len),
        "{answer:?}: every program runs"
    );
    let unfinished = world
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|line| line.contains("did not finish"))
        .cloned()
        .collect();
    Judged {
        outcome,
        ran,
        unfinished,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_post_install_program_that_exits_1_fails_the_setup_after_every_program_ran() {
    let judged = judge_first_program(Ok(1)).await;
    assert_eq!(judged.outcome, Err(SetupError::Program));
    assert_eq!(judged.ran, 2);
    assert_eq!(
        judged.unfinished,
        ["WARNING Nile: Setup: a PostInstall program did not finish (exit 1)"],
        "the exit code, and no path or command text"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_post_install_program_that_did_not_run_fails_the_setup() {
    let judged = judge_first_program(Err(StepFailed)).await;
    assert_eq!(judged.outcome, Err(SetupError::Program));
    assert_eq!(
        judged.unfinished,
        ["WARNING Nile: Setup: a PostInstall program did not finish (exit none)"]
    );
}

/// 3010 (restart required), 1638 (already installed) and 1641 (restart started) reach GameLib as 194, 102 and 105.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_post_install_program_whose_8_bit_exit_is_a_valid_return_is_done() {
    for code in [194, 102, 105] {
        let judged = judge_first_program(Ok(code)).await;
        assert_eq!(
            judged.outcome,
            Ok(SetupOutcome {
                blocking_failures: 0
            }),
            "{code}"
        );
        assert_eq!(judged.unfinished, Vec::<String>::new(), "{code}");
    }
}

#[test]
fn deltas_json_names_the_replay_differences() {
    let bytes = std::fs::read(golden_dir("setup").join("deltas.json"));
    let Ok(bytes) = bytes else {
        assert!(
            ONLY.is_some(),
            "deltas.json exists once the whole family replays"
        );
        return;
    };
    let file: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    let file = file.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = file.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut want = DELTAS.to_vec();
    want.sort_unstable();
    assert_eq!(
        keys, want,
        "deltas.json and the replay name the same deltas"
    );
    for (key, reason) in file {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key}: a delta carries its reason"
        );
    }
}

fn edited(case: &Value, edit: impl FnOnce(&mut Value)) -> Value {
    let mut copy = case.clone();
    edit(&mut copy);
    copy
}

fn case_named<'a>(cases: &'a [(String, Value)], name: &str) -> &'a Value {
    &cases
        .iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("{name} is on disk"))
        .1
}

#[tokio::test]
async fn a_case_with_one_field_edited_fails_naming_the_case_and_the_field() {
    let cases = golden_cases("setup");
    let mut failing: BTreeMap<(&str, &str), Value> = BTreeMap::new();
    let retry = "setup-win32-retry-then-ok--win32";
    let wine = "setup-wine-actions--linux";
    let pure = "pure-args--darwin";
    let ask = "ask-retry-yes--darwin";
    failing.insert(
        (retry, "result"),
        edited(case_named(&cases, retry), |c| {
            c["result"]["returned"]["blockingFailures"] = json!(3)
        }),
    );
    failing.insert(
        (retry, "spawnCalls"),
        edited(case_named(&cases, retry), |c| {
            c["spawnCalls"][0]["argv"][0] = json!("-NoLogo")
        }),
    );
    failing.insert(
        (retry, "dialogs"),
        edited(case_named(&cases, retry), |c| {
            c["dialogs"][0]["buttons"][0] = json!("Nope")
        }),
    );
    failing.insert(
        (wine, "wineCommands"),
        edited(case_named(&cases, wine), |c| {
            c["wineCommands"][0]["commandParts"][1] = json!("/x")
        }),
    );
    failing.insert(
        (wine, "log"),
        edited(case_named(&cases, wine), |c| {
            c["log"][1] = json!("INFO Nile: x")
        }),
    );
    failing.insert(
        (pure, "result"),
        edited(case_named(&cases, pure), |c| {
            c["result"]["returned"][0]["argv"][0] = json!("-NoLogo")
        }),
    );
    failing.insert(
        (ask, "result"),
        edited(case_named(&cases, ask), |c| {
            c["result"]["returned"] = json!("cancel")
        }),
    );
    for ((name, field), edit) in failing {
        let error = replay_case(name, &edit)
            .await
            .expect_err("an edited case does not replay");
        assert!(
            error.starts_with(&format!("{name}: ")) && error.contains(field),
            "{field}: {error}"
        );
    }
}

#[test]
fn the_scenarios_name_every_recorded_case() {
    // A case with no scenario would replay against an empty script and fail for the wrong reason; the table is checked against the
    // disk, so a new golden without its script is named here.
    let known = [
        "ask-retry-closed",
        "ask-retry-no",
        "ask-retry-no-dialogs",
        "ask-retry-rejects",
        "ask-retry-unknown-button",
        "ask-retry-yes",
        "pure-action-worked",
        "pure-args",
        "pure-parse-result",
        "retry-loop-all-pass",
        "retry-loop-none",
        "retry-loop-rounds",
        "setup-no-fuel",
        "setup-no-game",
        "setup-no-install-path",
        "setup-no-post-install",
        "setup-win32-actions",
        "setup-win32-closed-dialog",
        "setup-win32-invalid-return",
        "setup-win32-judged",
        "setup-win32-keep",
        "setup-win32-not-waited",
        "setup-win32-nothing-to-run",
        "setup-win32-retry-failed-only",
        "setup-win32-retry-give-up",
        "setup-win32-retry-then-ok",
        "setup-win32-spawn-rejects",
        "setup-win32-start-fails",
        "setup-win32-watchdog-pause",
        "setup-wine-actions",
        "setup-wine-check-fails",
        "setup-wine-engine-refused",
        "setup-wine-engine-use",
    ];
    for (name, _) in golden_cases("setup") {
        assert!(known.contains(&base_name(&name)), "{name} has no scenario");
    }
}
