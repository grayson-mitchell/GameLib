//! The production runner seam end to end (91-13, D-17): a legendary command run by the crate through
//! `CallRunnerSeam` (so `gamelib_launch::runner::call_runner` over a `SpawnClass::Helper` child) against
//! `gamelib-legendary-stub`, the stand-in binary that replays a recorded transcript.
//!
//! The stub is the user's alternative binary (`altLegendaryBin` of the global settings, the way a real user points
//! GameLib at their own legendary), so the crate resolves it exactly as it resolves the real one. The case it replays
//! and the files it writes (its record, one line per spawn) reach it through the runner host's environment, which is
//! the environment a real child inherits. The Epic status check is the launch crate's real one, over a fake status
//! page that says the store is up.
//!
//! The join, observe and shutdown tests share this rig.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::*;
use gamelib_core::process::Pipe;
use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_launch::runner::call_runner::{run_abort, RunnerHost};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_legendary::command::LegendaryCommand;
use gamelib_legendary::dispatch;
use gamelib_legendary::game::repair::repair;
use gamelib_legendary::game::sync_saves::sync_saves;
use gamelib_legendary::runner::{run_legendary, RunOptions};
use gamelib_legendary::stores;
use serde_json::json;

#[tokio::test]
async fn get_install_info_runs_the_stub_through_the_production_seam() {
    let rig = Rig::new();
    let case = transcript("info-json-installed");
    let args = [
        json!({ "appName": APP, "installPlatform": "Windows" }),
        rig.host(&case),
    ];

    let answer = dispatch("legendary_get_install_info", &args, &rig.ctx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    // The answer is the real `info --json` of the transcript.
    assert_eq!(answer, stdout_json("info-json-installed"));
    // The stub saw the argv `commandToArgsArray` builds and the config path of the context: the crate sets
    // `LEGENDARY_CONFIG_PATH` to the config directory (not under snap).
    let record = rig.recorded();
    assert_eq!(
        record["argv"],
        json!(["info", APP, "--json", "--platform", "Windows"])
    );
    assert_eq!(
        record["legendaryConfigPath"],
        json!(rig.ctx.paths.config_dir.to_string_lossy())
    );
    assert_eq!(rig.spawn_count(), 1);
    // The answer landed in the `legendary_install_info` store, key by key as the TS cache store writes it.
    let stored = stores::get_install_info(&rig.ctx, APP).expect("the info was not stored");
    assert_eq!(stored.to_value(), answer);
    assert!(rig
        .home
        .root()
        .join("store_cache")
        .join("legendary_install_info.json")
        .exists());

    // A second ask is answered from the store, as the TS does: no second spawn.
    let again = dispatch("legendary_get_install_info", &args, &rig.ctx)
        .await
        .unwrap();
    assert_eq!(again, answer);
    assert_eq!(rig.spawn_count(), 1, "a cached info ran legendary again");
}

/// The scripted replay (what the golden replays run through) and the real seam over the stub give one answer for the
/// same transcript, so the golden proof holds for the production path.
#[tokio::test]
async fn the_scripted_replay_answers_what_the_stub_answers() {
    use gamelib_legendary::testing::{RunnerScriptStep, ScriptedEpicStatus, ScriptedRunner};

    let stub = Rig::new();
    let case = transcript("info-json-installed");
    let args = [
        json!({ "appName": APP, "installPlatform": "Windows" }),
        stub.host(&case),
    ];
    let through_stub = dispatch("legendary_get_install_info", &args, &stub.ctx)
        .await
        .unwrap();

    let scripted = Rig::new();
    let runner = ScriptedRunner::new(
        vec![RunnerScriptStep::new(
            &["info", APP, "--json", "--platform", "Windows"],
            "info-json-installed",
        )],
        Vec::new(),
    );
    let ctx = scripted
        .ctx
        .clone()
        .with_runner(runner.clone())
        .with_epic_status(ScriptedEpicStatus::new(false));
    let through_script = dispatch(
        "legendary_get_install_info",
        &[args[0].clone(), json!({ "env": {}, "path": "" })],
        &ctx,
    )
    .await
    .unwrap();

    assert_eq!(through_script, through_stub);
    assert!(runner.misses().is_empty());
    // The same argv reached both runners.
    assert_eq!(
        runner.calls()[0]["commandParts"],
        stub.recorded()["argv"],
        "the scripted runner saw another argv than the stub"
    );
}

// ---------------------------------------------------------------------------------------------------------
// Join, observe and shutdown (D-17): the 88.2 runner's promises, kept by the crate's runs
// ---------------------------------------------------------------------------------------------------------

/// Polls `condition` every 10 ms until it holds, failing after `bound`.
async fn wait_for(what: &str, bound: Duration, condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < bound, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Ends the run registered under any of `ids` (the TS abort registry's `call(id)` reaches Rust through the
/// launch context's abort table), and answers how many ids named a run in flight.
fn abort_all(rig: &Rig, ids: &[&str]) -> usize {
    ids.iter()
        .filter(|id| run_abort(&rig.ctx.launch, id))
        .count()
}

/// Records what an observer is handed.
#[derive(Default)]
struct Observer {
    text: Mutex<String>,
}

impl OutputSink for Observer {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        self.text
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_str(text);
    }
}

/// Spec-less edge, concurrency (explicit): the refresh and the update check run the same `list --third-party` with
/// neither observing, so they share one spawn (the TS `callRunner` joined them too), and both answer.
#[tokio::test]
async fn join_a_refresh_and_an_update_check_share_one_spawn() {
    let rig = Rig::new();
    rig.sign_in();
    let case = held_list_case(rig.tmp.path());
    let host = rig.host(&case);

    let refresh = dispatch("legendary_refresh", std::slice::from_ref(&host), &rig.ctx);
    let check = dispatch(
        "legendary_list_updateable",
        std::slice::from_ref(&host),
        &rig.ctx,
    );
    let ender = async {
        wait_for("the stub to start", Duration::from_secs(30), || {
            rig.spawn_count() >= 1
        })
        .await;
        // One of the two calls is the run and holds its abort id; the other joined it.
        let mut ended = 0;
        let started = Instant::now();
        while ended == 0 {
            assert!(started.elapsed() < Duration::from_secs(30), "no run to end");
            ended = abort_all(&rig, &["legendary-refresh", "legendary-check-updates"]);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        ended
    };
    let (refreshed, checked, ended) = tokio::join!(refresh, check, ender);

    assert_eq!(ended, 1, "two runs were registered, not one shared run");
    assert_eq!(rig.spawn_count(), 1, "the identical runs spawned twice");
    assert_eq!(refreshed, Ok(json!({ "stderr": "", "stdout": "" })));
    // The aborted shared run answers `abort`, which the update check turns into no updates.
    assert_eq!(checked, Ok(json!([])));
}

/// A call that observes the stream never joins (49-REVIEW WR-01, Pitfall 14): next to an identical joinable run it
/// makes a second spawn, and its observer is handed the output.
#[tokio::test]
async fn join_an_observing_run_never_joins_an_identical_one() {
    let rig = Rig::new();
    rig.sign_in();
    let case = held_list_case(rig.tmp.path());
    let host = rig.host(&case);
    let runner_host: RunnerHost = serde_json::from_value(host.clone()).unwrap();
    let observer = Arc::new(Observer::default());

    let command = LegendaryCommand::plain("list").flag("--third-party");
    let observed = run_legendary(
        &rig.ctx,
        &command,
        RunOptions {
            abort_id: Some("legendary-observed".to_string()),
            observe: true,
            ..RunOptions::default()
        },
        &runner_host,
        observer.clone(),
    );
    let joinable = dispatch(
        "legendary_list_updateable",
        std::slice::from_ref(&host),
        &rig.ctx,
    );
    let ender = async {
        // Both stubs are running, and the observed one has written its first line to its pipe.
        wait_for("two spawns and output", Duration::from_secs(30), || {
            rig.spawn_count() >= 2 && !observer.text.lock().unwrap().is_empty()
        })
        .await;
        let ended = abort_all(&rig, &["legendary-observed", "legendary-check-updates"]);
        assert_eq!(ended, 2, "both runs were in flight under their own ids");
    };
    let (observed, joinable, ()) = tokio::join!(observed, joinable, ender);

    assert_eq!(rig.spawn_count(), 2, "an observing run joined another");
    let observed = observed.expect("the run started");
    assert_eq!(observed.abort, Some(true));
    assert_eq!(joinable, Ok(json!([])));
    let seen = observer.text.lock().unwrap().clone();
    assert!(
        seen.contains("Logging in"),
        "the observer was not handed the output: {seen:?}"
    );
}

/// An op holds its `guarded` registrant for the whole run and answers when the shutdown token fires, inside the
/// drain bound of the one exit budget. (The process-wide token is what ends a child: `shutdown_stub.rs`.)
#[tokio::test]
async fn shutdown_an_op_answers_within_the_drain_budget_and_releases_its_registrant() {
    let shutdown = Shutdown::new();
    let rig = Rig::with_shutdown(shutdown.clone());
    rig.sign_in();
    let case = held_list_case(rig.tmp.path());
    let host = rig.host(&case);

    let op = dispatch(
        "legendary_list_updateable",
        std::slice::from_ref(&host),
        &rig.ctx,
    );
    let driver = async {
        wait_for("the stub to start", Duration::from_secs(30), || {
            rig.spawn_count() >= 1
        })
        .await;
        let started = Instant::now();
        let drained = shutdown.clone();
        // `drain` cancels the token and then blocks until every registrant has dropped: the op's.
        let still_held =
            tokio::task::spawn_blocking(move || drained.drain(ExitBudget::DEFAULT.drain_budget()))
                .await
                .unwrap();
        (still_held, started.elapsed())
    };
    let (answer, (still_held, elapsed)) = tokio::join!(op, driver);

    assert_eq!(
        answer,
        Err("legendary_list_updateable:shutdown".to_string())
    );
    assert!(
        still_held.is_empty(),
        "the op still held a registrant at the deadline: {still_held:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");

    // A context's own token does not end a child (the process-wide one does): end it by its abort id and see it go.
    assert_eq!(abort_all(&rig, &["legendary-check-updates"]), 1);
    let pid = rig.spawned_pids()[0];
    wait_for("the stub to end", Duration::from_secs(20), || {
        !pid_alive(pid)
    })
    .await;
}

/// 91.1 review WR-01: in a Flatpak a game with no stored setting launches with GameMode on, the factory default there.
#[test]
fn a_flatpak_launch_reads_the_gamemode_default_as_on() {
    use gamelib_legendary::launch::{GamelibLaunchSteps, LaunchHosts, LaunchSteps};

    let rig = Rig::new();
    let ctx = rig.ctx.clone();
    let game_mode = |ctx: gamelib_legendary::ctx::LegendaryCtx| {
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

/// 91.1 review IN-01: an installed title with no recorded platform asks with no `--platform`, never an empty one.
#[tokio::test]
async fn an_empty_platform_is_left_out_of_the_info_argv() {
    let rig = Rig::new();
    let host = serde_json::from_value(rig.host(&transcript("info-json-installed"))).unwrap();
    gamelib_legendary::library::get_install_info(&rig.ctx, &host, APP, "")
        .await
        .unwrap();
    assert_eq!(rig.recorded()["argv"], json!(["info", APP, "--json"]));
}

// ---------------------------------------------------------------------------------------------------------
// The runner log (quick 261229-c3i): the seam writes each run's command line and end, never its output
// ---------------------------------------------------------------------------------------------------------

/// A made-up Epic account id: 32 hex digits.
const PLANTED_ID: &str = "0123456789abcdef0123456789abcdef";

/// A case the stub replays as one chunk on `pipe`, then exits with `code`.
fn printing_case(dir: &std::path::Path, pipe: &str, text: &str, code: i32) -> std::path::PathBuf {
    let case = dir.join(format!("printing-{pipe}-{code}"));
    std::fs::create_dir_all(&case).unwrap();
    std::fs::write(
        case.join("chunks.json"),
        json!([{ "pipe": pipe, "text": text, "delayMs": 0 }]).to_string(),
    )
    .unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "exit": { "code": code, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

/// The batches written to the legendary runner log, as text.
fn runner_log(log: &RecordingLog) -> String {
    log.all()
        .into_iter()
        .filter(|line| line.contains("target: Runner(Legendary)"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn host_of(rig: &Rig, case: &std::path::Path) -> RunnerHost {
    serde_json::from_value(rig.host(case)).unwrap()
}

#[tokio::test]
async fn a_save_sync_logs_neither_the_save_path_nor_what_legendary_printed() {
    let (rig, log) = Rig::logged();
    let save = rig.home.root().join("Saves").join(PLANTED_ID);
    let save = save.to_string_lossy().into_owned();
    let printed = format!("[cli] INFO: Computed save path: \"{save}\"\n");
    let case = printing_case(rig.tmp.path(), "stderr", &printed, 0);

    let answer = sync_saves(&rig.ctx, &host_of(&rig, &case), APP, "--skip-upload", &save)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    // The op's own answer still holds the output, and the child got the full path.
    assert!(answer.contains(PLANTED_ID), "{answer}");
    let argv = rig.recorded()["argv"].clone();
    assert!(
        argv.as_array().unwrap().contains(&json!(save)),
        "the child did not get the path: {argv}"
    );
    let all = log.all().join("\n");
    assert!(
        !all.contains(PLANTED_ID),
        "the account id was logged: {all}"
    );
    let runner = runner_log(&log);
    assert!(runner.contains("--save-path <redacted>"), "{runner}");
    assert!(
        runner.contains("Command ended with exit code 0"),
        "{runner}"
    );
}

#[tokio::test]
async fn a_printed_name_or_reply_reaches_no_log_and_both_runs_are_recorded() {
    let (rig, log) = Rig::logged();
    let status = printing_case(
        rig.tmp.path(),
        "stdout",
        "{\"account\": \"PLANTED Name\", \"games_available\": 1}\n",
        0,
    );
    let refused = printing_case(
        rig.tmp.path(),
        "stderr",
        "[Core] ERROR: {'account_id': 'PLANTED-id', 'displayName': 'PLANTED Name'}\n",
        1,
    );

    for (command, case) in [
        (LegendaryCommand::plain("status").flag("--json"), &status),
        (LegendaryCommand::plain("list"), &refused),
    ] {
        let caller = Arc::new(Observer::default());
        run_legendary(
            &rig.ctx,
            &command,
            RunOptions::default(),
            &host_of(&rig, case),
            caller.clone(),
        )
        .await
        .unwrap();
        // The stub did print it, so the check below is not empty.
        assert!(caller.text.lock().unwrap().contains("PLANTED"));
    }

    let all = log.all().join("\n");
    assert!(!all.contains("PLANTED"), "{all}");
    let runner = runner_log(&log);
    for line in [
        "status --json",
        "Command ended with exit code 0",
        "Process exited with code 1",
    ] {
        assert!(runner.contains(line), "{line} missing: {runner}");
    }
}

#[tokio::test]
async fn a_repair_names_its_game_log_in_the_runner_log() {
    let (rig, log) = Rig::logged();
    let case = quiet_case(rig.tmp.path());

    repair(&rig.ctx, &host_of(&rig, &case), APP)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    let runner = runner_log(&log);
    let named = format!("Output: games/{APP}_legendary/repair.log");
    assert!(runner.contains(&named), "{runner}");
}

// ---------------------------------------------------------------------------------------------------------
// Install info and a refused certificate (quick 261231-dm2)
// ---------------------------------------------------------------------------------------------------------

/// What legendary 0.21.0 prints when its own update check is refused: it carries on (seen live, cut).
const UPDATE_CHECK_LINE: &str = "[Core] WARNING: Checking for Legendary updates failed: SSLError(MaxRetryError(\"HTTPSConnectionPool(host='api.legendary.gl', port=443): Max retries exceeded (Caused by SSLError(SSLCertVerificationError(1, '[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed')))\"))\n";
/// What it prints when the login is refused, which ends the run (seen live, cut).
const LOGIN_LINES: &str = "[Core] ERROR: HTTP request for login failed: SSLError(MaxRetryError(\"HTTPSConnectionPool(host='account-public-service-prod03.ol.epicgames.com', port=443): Max retries exceeded (Caused by SSLError(SSLCertVerificationError(1, '[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed')))\"))\n[cli] ERROR: Log in failed!\n";

/// `legendary_get_install_info` over a legendary that prints `stderr`, then `stdout`, and exits with `code`: the
/// answer, the runs it took, and every line logged.
async fn install_info_of(
    stdout: &str,
    stderr: &str,
    code: i32,
) -> (Result<serde_json::Value, String>, usize, String) {
    let (rig, log) = Rig::logged();
    let case = rig.tmp.path().join("install-info");
    std::fs::create_dir_all(&case).unwrap();
    let mut chunks = vec![json!({ "pipe": "stderr", "text": stderr, "delayMs": 0 })];
    if !stdout.is_empty() {
        chunks.push(json!({ "pipe": "stdout", "text": stdout, "delayMs": 0 }));
    }
    std::fs::write(case.join("chunks.json"), json!(chunks).to_string()).unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "exit": { "code": code, "signal": null } }).to_string(),
    )
    .unwrap();
    let args = [
        json!({ "appName": APP, "installPlatform": "Windows" }),
        rig.host(&case),
    ];
    let answer = dispatch("legendary_get_install_info", &args, &rig.ctx).await;
    (answer, rig.spawn_count(), log.all().join("\n"))
}

fn unread(leaf: &str) -> Result<serde_json::Value, String> {
    Err(format!(
        "Failed to parse install info for {APP} with: {leaf}"
    ))
}

#[tokio::test]
async fn an_install_info_run_refused_for_a_certificate_ends_in_the_fixed_word() {
    let stderr = format!("{UPDATE_CHECK_LINE}{LOGIN_LINES}");
    let (answer, runs, lines) = install_info_of("", &stderr, 1).await;
    assert_eq!(answer, unread("certificate-rejected"));
    assert_eq!(runs, 1);
    for text in ["CERTIFICATE_VERIFY_FAILED", "epicgames.com", "Max retries"] {
        assert!(!lines.contains(text), "{text} reached a log: {lines}");
    }
}

/// The update check's line says nothing: legendary carries on past it.
#[tokio::test]
async fn a_refused_update_check_alone_is_not_the_cause() {
    let (answer, _, _) = install_info_of("", UPDATE_CHECK_LINE, 1).await;
    assert_eq!(answer, unread("invalid-json"));
}

#[tokio::test]
async fn an_install_info_answer_after_a_refused_update_check_is_the_info() {
    let info = "{\"manifest\": {\"download_size\": 5}}\n";
    let (answer, runs, _) = install_info_of(info, UPDATE_CHECK_LINE, 0).await;
    assert_eq!(answer, Ok(json!({ "manifest": { "download_size": 5 } })));
    assert_eq!(runs, 1);
}
