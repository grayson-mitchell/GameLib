//! The Rust replay of `golden/launch` (92.2-12 recorded it from the deployed `launchGame`, `SideloadGame.stop` and
//! `resolveLaunchUmuId`, D-13): every case, through [`gamelib_sideload::launch`] over a fake profile with the game's entry in the
//! library and its executable on disk.
//!
//! The launcher steps are SCRIPTED (`replyNote`: a sideload spawns no runner binary, so no capture exists, D-05): they answer what
//! the TS rig's launcher answered and record each call in the TS shape. What is pinned is what the launch does with them: the
//! order, the arguments each step is handed, the runner call (its binary, directory, wrappers, environment, track key and spawn
//! class), the wine command, the permission probe and change on the real file, the status frame, the dialog, the general log, the
//! game's own log and its rotation, and the tracked kills.
//!
//! Every comparison is proved able to fail by editing a copy of a case (82 D-05).
mod common;

use common::{build_rig, compare_effects, Rig};
use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};
use gamelib_sideload::launch::{
    known_fix_facts, launch, resolve_launch_umu_id, stop, LaunchArguments, LaunchRequest,
};
use gamelib_sideload::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use serde_json::{json, Value};

const FAMILY: &str = "launch";
/// The cases the oracle records (`CASE_FLOOR` of `launch.oracle.test.ts`): the committed MANIFEST says no fewer.
const CASE_FLOOR: usize = 40;
const TRACER: &str = "native-linux--linux";

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

/// The differences `deltas.json` names that change a recorded case's answer; the file holds these and the ones the unit tests
/// below pin (cases the recording has no scenario for).
const REPLAY_DELTAS: [&str; 3] = [
    "sideload-launch-honours-launch-arguments",
    "sideload-launch-raises-by-install-folder",
    "sideload-launch-restores-the-games-own-permissions",
];

/// What the golden expects after the named differences: each rewrite is one case's, documented in `deltas.json`.
fn apply_deltas(id: &str, expected: &mut Value) {
    delta_launch_option_is_honoured(id, expected);
    delta_restores_the_games_own_permissions(id, expected);
    delta_raises_by_install_folder(expected);
}

/// `sideload-launch-raises-by-install-folder` (quick 261224-854): the TS raised the window of the process named like the
/// executable; Rust raises whatever Windows process runs from the executable's folder, so a launcher stub's child is found.
/// Cases: every macOS Wine launch that raised. The folder is the one the wine command starts in.
fn delta_raises_by_install_folder(expected: &mut Value) {
    let folder = expected["wineCommands"][0]["startFolder"].clone();
    for raise in expected["windowRaises"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        *raise = json!({ "context": raise["context"], "installPath": folder });
    }
}

/// `sideload-launch-restores-the-games-own-permissions` (92.3 WR-02): after the run the TS chmodded the first wrapper, which the
/// shift had put in `executable`, and its ENOENT threw over the clean run. Rust restores the game's own path, best effort. Case:
/// native-wrappers--linux. TS: chmod `gamemoderun`, the chmod error logged, `An exception occurred` and the error in the game's
/// log, `launched: false`; Rust: chmod `<HOME>/Games/Oracle/game` (left at 0o775), none of those lines, `launched: true` (the
/// run was clean).
fn delta_restores_the_games_own_permissions(id: &str, expected: &mut Value) {
    if id != "native-wrappers--linux" {
        return;
    }
    for call in expected["chmodCalls"].as_array_mut().into_iter().flatten() {
        if call["path"] == "gamemoderun" {
            call["path"] = json!("<HOME>/Games/Oracle/game");
        }
    }
    expected["result"]["returned"]["launched"] = json!(true);
    // The restore reaches the game, so it leaves the game at 0o775 as every unwrapped Linux run does (native-linux-executable).
    expected["executableMode"]["after"] = json!("0o775");
    if let Some(logs) = expected["logs"].as_array_mut() {
        logs.retain(|line| {
            !line["text"]
                .as_str()
                .is_some_and(|t| t.contains("chmod 'gamemoderun'"))
        });
    }
    expected["writerLines"] = json!([]);
    if let Some(timeline) = expected["timeline"].as_array_mut() {
        timeline.retain(|event| {
            !event
                .as_str()
                .is_some_and(|e| e.starts_with("writer ERROR"))
        });
    }
}

/// `sideload-launch-honours-launch-arguments`: the TS dropped the funnel's `launchArguments`; the recorded case sent the basic
/// option `-windowed`, which the game's own run now carries. Case: launch-option-ignored--linux. TS: no argument; Rust:
/// `-windowed`, in the run, the launch line and the timeline.
fn delta_launch_option_is_honoured(id: &str, expected: &mut Value) {
    if id != "launch-option-ignored--linux" {
        return;
    }
    for call in expected["runnerCalls"].as_array_mut().into_iter().flatten() {
        call["commandParts"] = json!(["-windowed"]);
    }
    for line in expected["logs"].as_array_mut().into_iter().flatten() {
        if let Some(text) = line["text"].as_str() {
            line["text"] = json!(format!("{text}-windowed"));
        }
    }
    for event in expected["timeline"].as_array_mut().into_iter().flatten() {
        if event == "runner undefined" {
            *event = json!("runner -windowed");
        }
    }
}

/// The funnel's `launch` frame for a case: the log hand-off the case set (the default is a writer that is on and owes the
/// rotation) and the caller's arguments.
fn request_of(rig: &Rig) -> LaunchRequest {
    let input = &rig.world.input;
    let log = &input["launch"]["log"];
    let wire = LogHandOffWire {
        target: LogTargetWire {
            kind: "game",
            app_name: common::APP.to_string(),
            runner: "sideload",
            log_type: "launch",
        },
        disabled: log["disabled"].as_bool().unwrap_or(false),
        rotate: log["rotate"].as_bool().unwrap_or(true),
    };
    LaunchRequest {
        app_name: common::APP.to_string(),
        launch_arguments: input["launch"]
            .get("launchArguments")
            .and_then(|option| serde_json::from_value::<LaunchArguments>(option.clone()).ok()),
        args: input["launch"]["args"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|a| a.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        no_gui: false,
        log: wire.to_runner_hand_off(),
        host: rig.host.clone(),
    }
}

async fn run_case(name: &str, golden: &Value) -> Result<(), String> {
    let mut golden = golden.clone();
    apply_deltas(name, &mut golden);
    let golden = &golden;
    let rig = build_rig(name, golden)?;
    let mode_before = rig.mode();
    let entry = golden["entry"].as_str().unwrap_or_default();
    let steps = rig.steps.as_ref();
    let ctx = &rig.world.ctx;

    let got = match entry {
        "answerFunnelHook launch" => launch(ctx, steps, request_of(&rig)).await.to_value(),
        "SideloadGame.stop" => {
            stop(ctx, steps, common::APP).await;
            Value::Null
        }
        "resolveLaunchUmuId" => resolve_launch_umu_id(ctx, steps, common::APP)
            .await
            .map_or(Value::Null, Value::String),
        "readKnownFixes, readKnownFixLaunchOverridesSync" => {
            known_fix_facts(ctx, common::APP, None)
        }
        other => {
            return Err(format!(
                "{name}: an entry this replay does not know: {other}"
            ))
        }
    };

    let want = &golden["result"]["returned"];
    check(common::same_on_host(&got, want), || {
        format!("{name}: answered {got}, the recording answered {want}")
    })?;
    check(golden["threw"].is_null(), || {
        format!("{name}: the recording threw {}", golden["threw"])
    })?;
    compare_effects(name, &rig, golden, &mode_before, false)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_tracer_case_replays() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    run_case(TRACER, golden).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_launch_golden_replays() {
    let cases = golden_cases(FAMILY);
    let (count, floor) = manifest_of(&golden_dir(FAMILY));
    assert!(
        floor >= CASE_FLOOR && count >= floor,
        "the manifest's floor was lowered"
    );
    assert_eq!(cases.len(), count, "the manifest's count is the corpus");
    let mut failures = Vec::new();
    for (name, golden) in &cases {
        if let Err(text) = run_case(name, golden).await {
            failures.push(text);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_floor(FAMILY, cases.len(), count);
}

/// A comparison that cannot fail proves nothing (82 D-05): editing a copy of a case makes the replay fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_recording_fails_the_replay() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    for edit in [
        |g: &mut Value| g["result"]["returned"]["rotated"] = json!(false),
        |g: &mut Value| g["runnerCalls"][0]["runner"]["bin"] = json!("other"),
        |g: &mut Value| g["runnerCalls"][0]["spawnClass"] = json!("helper"),
        |g: &mut Value| g["statusUpdates"] = json!([]),
        |g: &mut Value| g["logs"][0]["text"] = json!("x"),
        |g: &mut Value| g["timeline"] = json!([]),
        |g: &mut Value| g["rust"] = json!([]),
        |g: &mut Value| g["launcherCalls"][1]["step"] = json!("setupEnvVars"),
        |g: &mut Value| g["chmodCalls"] = json!([]),
        |g: &mut Value| g["executableMode"]["after"] = json!("0o644"),
    ] {
        let mut copy = golden.clone();
        edit(&mut copy);
        // The mode and the permission calls are Unix-only comparisons.
        if !cfg!(unix)
            && (copy["chmodCalls"] != golden["chmodCalls"]
                || copy["executableMode"] != golden["executableMode"])
        {
            continue;
        }
        assert!(
            run_case(TRACER, &copy).await.is_err(),
            "an edited recording passed"
        );
    }
}

/// The game is a `SpawnClass::Game` child (D-05, D-17): the recorded runner call says so, and so does the crate's source.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_game_is_a_game_class_child() {
    let cases = golden_cases(FAMILY);
    for (name, golden) in &cases {
        for call in golden["runnerCalls"].as_array().into_iter().flatten() {
            assert_eq!(call["spawnClass"], json!("game"), "{name}");
        }
    }
    let rig = {
        let (_, golden) = cases.iter().find(|(n, _)| n == TRACER).unwrap();
        build_rig(TRACER, golden).unwrap()
    };
    launch(&rig.world.ctx, rig.steps.as_ref(), request_of(&rig)).await;
    let calls = rig.records.runner_calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["spawnClass"], json!("game"));
}

/// The rig of a copy of `case` after `edit`.
fn rig_edited(case: &str, edit: impl FnOnce(&mut Value)) -> Rig {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == case)
        .unwrap_or_else(|| panic!("the case {case} is committed"));
    let mut copy = golden.clone();
    edit(&mut copy);
    build_rig(case, &copy).expect("the rig builds")
}

/// What a launch over `rig` answered.
async fn launch_rig(rig: &Rig) -> Value {
    launch(&rig.world.ctx, rig.steps.as_ref(), request_of(rig))
        .await
        .to_value()
}

/// A launch of a copy of `case` after `edit`: the rig, and what the launch answered.
async fn launch_edited(case: &str, edit: impl FnOnce(&mut Value)) -> (Rig, Value) {
    let rig = rig_edited(case, edit);
    let answer = launch_rig(&rig).await;
    (rig, answer)
}

/// Delta `sideload-launch-reads-the-run-result`: a native run that failed to start is not a launch.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_run_that_failed_to_start_answers_not_launched() {
    let (rig, answer) = launch_edited("runner-fails--linux", |g| {
        g["input"]["reply"] =
            json!([{ "result": { "error": "synthetic run failure at /secret/path --token" } }]);
    })
    .await;
    assert_eq!(answer["launched"], json!(false));
    let lines = rig.world.recorded.log_lines();
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("Error launching game: the run did not start")),
        "{lines:?}"
    );
    let written = rig.world.recorded.writer_lines.lock().unwrap().clone();
    assert!(
        written
            .iter()
            .any(|l| l["text"] == "Error launching game: the run did not start"),
        "{written:?}"
    );
    // The run's own error is never worded: no path, no argument.
    let everything = format!("{lines:?}{written:?}");
    assert!(!everything.contains("/secret/path") && !everything.contains("--token"));
    assert_eq!(
        rig.records.runner_calls.lock().unwrap().len(),
        1,
        "the run was asked for once"
    );
}

/// 98.5-18: a wine program the OS could not start is not a launch. The launch answers `launched: false` in fixed words, and the
/// spawn error's own text (a path, an argument) never reaches the log or the launch writer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wine_program_that_could_not_be_started_answers_not_launched() {
    let (rig, answer) = launch_edited("launcher-args--linux", |g| {
        g["input"]["wineRun"] = json!({ "spawnFailed": true });
    })
    .await;
    assert_eq!(answer["launched"], json!(false));
    let lines = rig.world.recorded.log_lines();
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("Error launching game: the run did not start")),
        "{lines:?}"
    );
    let written = rig.world.recorded.writer_lines.lock().unwrap().clone();
    assert!(
        written
            .iter()
            .any(|l| l["text"] == "Error launching game: the run did not start"),
        "{written:?}"
    );
    assert_eq!(rig.records.wine_commands.lock().unwrap().len(), 1);
}

/// 98.5-18: a wine game that ran and ended with a non-zero code did start: it stays launched, with no failure line.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wine_game_that_ran_and_exited_non_zero_is_still_launched() {
    let (rig, answer) = launch_edited("launcher-args--linux", |g| {
        g["input"]["wineRun"] = json!({ "spawnFailed": false, "code": 1 });
    })
    .await;
    assert_eq!(answer["launched"], json!(true));
    let lines = rig.world.recorded.log_lines();
    assert!(
        !lines.iter().any(|l| l.contains("the run did not start")),
        "{lines:?}"
    );
}

/// Delta `sideload-launch-restores-the-games-own-permissions` (92.3 WR-02): with wrappers on, the permissions restore after the
/// run names the game, never a wrapper, and the run's clean result stands.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_permissions_restore_after_a_wrapped_run_names_the_game_not_a_wrapper() {
    if !cfg!(unix) {
        return;
    }
    let (rig, answer) = launch_edited("native-wrappers--linux", |_| {}).await;
    assert_eq!(answer["launched"], json!(true));
    let chmods = rig.records.chmod_calls.lock().unwrap().clone();
    assert!(!chmods.is_empty(), "the restore ran");
    for call in &chmods {
        let path = call["path"].as_str().unwrap_or_default();
        assert!(
            path.ends_with("Games/Oracle/game"),
            "the restore names the game: {chmods:?}"
        );
    }
}

/// 92.3 WR-03: a game that ran and exited non-zero, or was ended by a signal, did start. It answers `launched: true` and its exit
/// code or signal is logged in fixed words, never "the run did not start". A malformed tail is a run that did not start.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_game_that_ran_and_exited_badly_is_launched_and_its_exit_is_logged() {
    for (error, line) in [
        ("Process exited with code 3", "The game exited with code 3"),
        (
            "Process exited with code -1",
            "The game exited with code -1",
        ),
        (
            "Process terminated with signal SIGSEGV",
            "The game was ended by signal SIGSEGV",
        ),
    ] {
        let (rig, answer) = launch_edited("runner-fails--linux", |g| {
            g["input"]["reply"] = json!([{ "result": { "error": error } }]);
        })
        .await;
        assert_eq!(answer["launched"], json!(true), "{error}");
        let lines = rig.world.recorded.log_lines();
        assert!(
            lines.iter().any(|l| l.ends_with(line)),
            "{error}: {lines:?}"
        );
        assert!(
            !lines.iter().any(|l| l.contains("the run did not start")),
            "{error}: {lines:?}"
        );
        let written = rig.world.recorded.writer_lines.lock().unwrap().clone();
        assert!(
            written.iter().any(|l| l["text"] == line),
            "{error}: {written:?}"
        );
    }
    // Only the exact shapes: a tail that is not a number or a signal name is a run that did not start.
    let (rig, answer) = launch_edited("runner-fails--linux", |g| {
        g["input"]["reply"] =
            json!([{ "result": { "error": "Process exited with code 1 at /secret/path" } }]);
    })
    .await;
    assert_eq!(answer["launched"], json!(false));
    let lines = rig.world.recorded.log_lines();
    assert!(lines
        .iter()
        .any(|l| l.ends_with("Error launching game: the run did not start")));
    assert!(!format!("{lines:?}").contains("/secret/path"));
}

/// An aborted run is the player ending the game: still a launch. A clean run is one too (the recorded case).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_aborted_run_and_a_clean_run_are_launched() {
    let (_, aborted) = launch_edited("runner-fails--linux", |g| {
        g["input"]["reply"] = json!([{ "result": { "error": "killed", "abort": true } }]);
    })
    .await;
    assert_eq!(aborted["launched"], json!(true));
    let (_, clean) = launch_edited("runner-fails--linux", |_| {}).await;
    assert_eq!(clean["launched"], json!(true));
}

/// Delta `sideload-launch-checks-wine-prepare`: a wine prepare that failed ends the launch, with its reason in the game's own log
/// and the dialog; no command runs and no `playing` status is sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_wine_prepare_stops_the_launch() {
    let (rig, answer) = launch_edited("wine--linux", |g| {
        g["input"]["launcher"]["prepareWineLaunch"] =
            json!({ "success": false, "failureReason": "synthetic prefix refusal" });
    })
    .await;
    assert_eq!(answer["launched"], json!(false));
    let written = rig.world.recorded.writer_lines.lock().unwrap().clone();
    assert!(
        written
            .iter()
            .any(|l| l["level"] == "ERROR"
                && l["text"] == "Launch aborted: synthetic prefix refusal"),
        "{written:?}"
    );
    let dialogs = rig.world.recorded.dialogs.lock().unwrap().clone();
    assert_eq!(dialogs.len(), 1, "{dialogs:?}");
    assert_eq!(dialogs[0]["message"], json!("synthetic prefix refusal"));
    assert!(rig.records.wine_commands.lock().unwrap().is_empty());
    assert!(rig.world.recorded.status_updates.lock().unwrap().is_empty());
}

/// A prepare that failed with no reason is `Launch aborted: undefined` in the game's log (as every store launch writes it) and
/// shows no dialog.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_wine_prepare_without_a_reason_shows_no_dialog() {
    let (rig, answer) = launch_edited("wine--linux", |g| {
        g["input"]["launcher"]["prepareWineLaunch"] = json!({ "success": false });
    })
    .await;
    assert_eq!(answer["launched"], json!(false));
    let written = rig.world.recorded.writer_lines.lock().unwrap().clone();
    assert!(
        written
            .iter()
            .any(|l| l["text"] == "Launch aborted: undefined"),
        "{written:?}"
    );
    assert!(rig.world.recorded.dialogs.lock().unwrap().is_empty());
    assert!(rig.records.wine_commands.lock().unwrap().is_empty());
}

/// The line a Windows program that is not there is answered with, in the general log and the game's own (delta
/// `sideload-launch-checks-the-program-is-there`, decided in 98.5-36). Fixed: it names no path.
const PROGRAM_MISSING_LINE: &str = "Error launching game: the program file is not there";

/// Delta `sideload-launch-checks-the-program-is-there` (decided `say-so` in 98.5-36): a game under Wine whose program file is
/// gone answers `launched: false` before the store prepare, the Wine prepare, the `playing` status, the window raise and the Wine
/// command. Both logs hold the one fixed line, which names no path.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wine_program_that_is_not_there_answers_not_launched_before_anything_starts() {
    let (rig, answer) = launch_edited("wine--darwin", |g| {
        g["input"]["spec"]["noFile"] = json!(true);
    })
    .await;
    assert_eq!(answer["launched"], json!(false));
    let lines = rig.world.recorded.log_lines();
    assert!(
        lines.iter().any(|l| l.ends_with(PROGRAM_MISSING_LINE)),
        "{lines:?}"
    );
    let written = rig.world.recorded.writer_lines.lock().unwrap().clone();
    assert!(
        written.iter().any(|l| l["text"] == PROGRAM_MISSING_LINE),
        "{written:?}"
    );
    // Nothing was prepared, said or started.
    let calls = rig.records.launcher_calls.lock().unwrap().clone();
    assert!(calls.is_empty(), "no launcher step ran: {calls:?}");
    assert!(rig.records.wine_commands.lock().unwrap().is_empty());
    assert!(rig.records.window_raises.lock().unwrap().is_empty());
    assert!(rig.records.runner_calls.lock().unwrap().is_empty());
    assert!(rig.world.recorded.status_updates.lock().unwrap().is_empty());
    assert!(rig.world.recorded.dialogs.lock().unwrap().is_empty());
    // The line names no path: not the home, not the program.
    let everything = format!("{lines:?}{written:?}");
    let home = rig.world.roots.home.to_string_lossy().into_owned();
    assert!(
        !everything.contains(&home) && !everything.contains("game.exe"),
        "{everything}"
    );
    // The same case with its file there starts as it always did.
    let (rig, answer) = launch_edited("wine--darwin", |_| {}).await;
    assert_eq!(answer["launched"], json!(true));
    assert_eq!(rig.records.wine_commands.lock().unwrap().len(), 1);
}

/// The program checked is the one that would run: the game's `targetExe` setting and a player's alternative executable replace
/// the stored one. A native game is not asked (its permission step already fails on a missing file).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_program_checked_is_the_one_that_would_run() {
    let (rig, answer) = launch_edited("wine-target-exe--darwin", |g| {
        g["input"]["spec"]["noFile"] = json!(true);
    })
    .await;
    assert_eq!(answer["launched"], json!(false));
    assert_eq!(
        rig.records.program_checks.lock().unwrap().clone(),
        vec!["/opt/oracle/other.exe".to_string()],
        "targetExe replaces the stored executable"
    );

    let (rig, answer) = launch_edited("wine--darwin", |g| {
        g["input"]["spec"]["noFile"] = json!(true);
        g["input"]["launch"]["launchArguments"] =
            json!({ "type": "altExe", "executable": "bin/alt.exe" });
    })
    .await;
    assert_eq!(answer["launched"], json!(false));
    let checked = rig.records.program_checks.lock().unwrap().clone();
    assert_eq!(checked.len(), 1, "{checked:?}");
    assert!(
        std::path::Path::new(&checked[0]).ends_with("Games/Oracle/bin/alt.exe"),
        "an alternative executable replaces it: {checked:?}"
    );

    let (rig, _) = launch_edited("native-mac-app-missing--darwin", |_| {}).await;
    assert!(
        rig.records.program_checks.lock().unwrap().is_empty(),
        "a native game is not asked"
    );
}

/// The production step counts only a certain "not found" as missing: a relative path, a Windows path typed by hand on this host,
/// and a file whose presence cannot be read are not missing, so the launch goes on as it did.
#[test]
fn only_an_absolute_path_that_is_certainly_not_there_is_missing() {
    use gamelib_sideload::launch::{GamelibLaunchSteps, LaunchHosts, LaunchSteps};

    let rig = rig_edited("wine--darwin", |_| {});
    let steps = GamelibLaunchSteps::new(rig.world.ctx.clone(), LaunchHosts::default());
    let there = rig.executable.clone().expect("the rig planted the program");
    assert!(there.is_file());
    assert!(
        !steps.program_missing(&there.to_string_lossy()),
        "it is there"
    );
    let gone = rig.world.roots.home.join("Games/Oracle/not-there.exe");
    assert!(
        steps.program_missing(&gone.to_string_lossy()),
        "absolute and not found"
    );
    assert!(!steps.program_missing("game.exe"), "not absolute");
    assert!(!steps.program_missing(""), "empty is not a path");
    #[cfg(unix)]
    assert!(
        !steps.program_missing("C:\\Games\\Oracle\\game.exe"),
        "a Windows path is not absolute on this host"
    );
    // The two errors that leave presence unknown, both unix errors: a folder that cannot be searched, and a file in the
    // way of the path (`ENOTDIR`). Windows answers "path not found" for the second, and there that is right: no program
    // can be under a file.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = rig.world.roots.home.join("locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let inside = locked.join("game.exe");
        let missing = steps.program_missing(&inside.to_string_lossy());
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!missing, "a permission error is not a missing file");
        let in_the_way = there.join("inside");
        assert!(!steps.program_missing(&in_the_way.to_string_lossy()));
    }
}

/// The one case `sideload-launch-honours-launch-arguments` rewrites is the one it names, and the file names every launch delta.
#[test]
fn the_launch_deltas_are_named_and_change_only_their_case() {
    for (name, golden) in &golden_cases(FAMILY) {
        let mut copy = golden.clone();
        apply_deltas(name, &mut copy);
        assert_eq!(
            &copy != golden,
            name == "launch-option-ignored--linux"
                || name == "native-wrappers--linux"
                || golden["windowRaises"]
                    .as_array()
                    .is_some_and(|raises| !raises.is_empty()),
            "{name}: a delta applied (or missing)"
        );
    }
    let bytes = std::fs::read(golden_dir(FAMILY).join("deltas.json")).expect("deltas.json");
    let deltas: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    let mut keys: Vec<&str> = deltas
        .as_object()
        .expect("deltas.json is an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    let mut known = vec![
        "launch-chmod-error-text",
        "launch-flush-log-forwarder-is-ts-only",
        "sideload-launch-checks-the-program-is-there",
        "sideload-launch-checks-wine-prepare",
        "sideload-launch-reads-the-run-result",
        "sideload-stop-unknown-app-is-a-no-op",
    ];
    known.extend(REPLAY_DELTAS);
    known.sort_unstable();
    assert_eq!(keys, known, "deltas.json names exactly the launch deltas");
    for (key, reason) in deltas.as_object().unwrap() {
        assert!(
            reason.as_str().is_some_and(|text| text.len() > 40),
            "{key} says why"
        );
    }
}

/// Delta `sideload-launch-honours-launch-arguments`: a basic option's parameters come first, then the caller's arguments, split
/// the way a launcher argument is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_basic_option_is_split_and_placed_before_the_callers_arguments() {
    let (rig, answer) = launch_edited("launch-option-ignored--linux", |g| {
        g["input"]["launch"]["launchArguments"] =
            json!({ "type": "basic", "parameters": "-windowed \"two words\"" });
        g["input"]["launch"]["args"] = json!(["--caller"]);
    })
    .await;
    assert_eq!(answer["launched"], json!(true));
    let calls = rig.records.runner_calls.lock().unwrap().clone();
    assert_eq!(
        calls[0]["commandParts"],
        json!(["-windowed", "two words", "--caller"])
    );
}

/// A DLC option and a missing one carry no parameters; an unterminated quote is the launch's exception path.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_a_basic_option_carries_parameters() {
    let (rig, _) = launch_edited("launch-option-ignored--linux", |g| {
        g["input"]["launch"]["launchArguments"] = json!({ "type": "dlc", "parameters": "-nope" });
    })
    .await;
    let calls = rig.records.runner_calls.lock().unwrap().clone();
    assert_eq!(calls[0]["commandParts"], json!([]));

    let (rig, answer) = launch_edited("launch-option-ignored--linux", |g| {
        g["input"]["launch"]["launchArguments"] =
            json!({ "type": "basic", "parameters": "\"unterminated" });
    })
    .await;
    assert_eq!(answer["launched"], json!(false));
    assert!(rig.records.runner_calls.lock().unwrap().is_empty());
}

/// An alternative executable inside the install folder runs in place of the game's own; one outside it (an absolute path, a
/// `..` climb) is ignored with one fixed line and the game's own runs. T-92.3-09.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_alternative_executable_runs_only_from_inside_the_install_folder() {
    let rig = rig_edited("launch-option-ignored--linux", |g| {
        g["input"]["launch"]["launchArguments"] =
            json!({ "type": "altExe", "executable": "bin/alt.sh" });
    });
    // The alternative executable is a file in the install folder, as the game's own is.
    let alt = rig.world.roots.home.join("Games/Oracle/bin/alt.sh");
    common::write(&alt, "#!/bin/sh\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&alt, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let answer = launch_rig(&rig).await;
    assert_eq!(answer["launched"], json!(true));
    let calls = rig.records.runner_calls.lock().unwrap().clone();
    assert_eq!(calls[0]["runner"]["bin"], json!("alt.sh"));
    let dir = calls[0]["runner"]["dir"].as_str().unwrap().to_string();
    assert!(
        std::path::Path::new(&dir).ends_with("Games/Oracle/bin"),
        "{dir}"
    );

    for outside in [
        "../Other/game",
        "bin/../../Other/game",
        "/definitely/not/the/install/folder/game",
        "",
    ] {
        let (rig, answer) = launch_edited("launch-option-ignored--linux", |g| {
            g["input"]["launch"]["launchArguments"] =
                json!({ "type": "altExe", "executable": outside });
        })
        .await;
        assert_eq!(answer["launched"], json!(true), "{outside}");
        let calls = rig.records.runner_calls.lock().unwrap().clone();
        assert_eq!(calls[0]["runner"]["bin"], json!("game"), "{outside}");
        let lines = rig.world.recorded.log_lines();
        assert!(
            lines.iter().any(|l| l.ends_with(
                "Ignoring the alternative executable: it is not inside the game's install folder"
            )),
            "{outside}: {lines:?}"
        );
        assert!(
            !lines
                .iter()
                .any(|l| l.contains("Other") || l.contains("definitely")),
            "{outside}: the line names no path: {lines:?}"
        );
    }
}

/// 91.1 review WR-01: in a Flatpak a game with no stored setting launches with GameMode on, the factory default there.
#[test]
fn a_flatpak_launch_reads_the_gamemode_default_as_on() {
    use gamelib_sideload::launch::{GamelibLaunchSteps, LaunchHosts, LaunchSteps};

    let rig = rig_edited("wine--darwin", |_| {});
    let ctx = rig.world.ctx.clone();
    let game_mode = |ctx: gamelib_sideload::ctx::SideloadCtx| {
        GamelibLaunchSteps::new(ctx, LaunchHosts::default()).game_settings("NeverConfigured")
            ["useGameMode"]
            .clone()
    };
    assert_eq!(game_mode(ctx.clone()), json!(false), "not a Flatpak");
    let mut flatpak = ctx;
    let mut launch = (*flatpak.launch).clone();
    launch.engine = gamelib_engine::testing::in_a_flatpak(&launch.engine);
    flatpak.launch = std::sync::Arc::new(launch);
    assert_eq!(game_mode(flatpak), json!(true), "a Flatpak");
}
