//! The run-activity table of `run_gogdl` (92-27, WR-06): a process-static table that lets identical unobserved runs
//! share one idle watch.
//!
//! - It keys a run by a hash of the argv, never the argv text: a `--code` or a branch `--password` value is not held in
//!   process memory for the life of the run (and not at all after it).
//! - Only the call that created a record marks it finished. A joined caller that is dropped early (a cancelled op)
//!   must not finish a run another call is still waiting on, or the next identical call would start a second record
//!   for the same spawn.
//!
//! The table is a process static, so these tests run in their own binary and one at a time (`SERIAL`).
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use common::*;
use gamelib_gog::command::{GogdlCommand, Secret};
use gamelib_gog::runner::{
    activity_records_live, activity_table_dump, run_gogdl, RunError, RunOptions,
};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use serde_json::json;

const MARKER: &str = "gamelib-secret-marker";

/// One test at a time: the table is shared by every test of this process.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn runner_host(rig: &Rig, case: &Path) -> RunnerHost {
    serde_json::from_value(rig.host(case)).unwrap()
}

fn options(idle: Duration) -> RunOptions {
    RunOptions {
        abort_id: Some("gogdl-activity".to_string()),
        idle_timeout: Some(idle),
        ..RunOptions::default()
    }
}

/// A case the stub replays with no output and then holds until it is killed.
fn silent_case(dir: &Path) -> PathBuf {
    let case = dir.join("silent-hold");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::write(case.join("chunks.json"), "[]").unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "hold": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

/// Runs the stub once outside the crate so the first exec of a fresh binary is not counted against an idle bound.
fn warm_up_the_stub(dir: &Path) {
    let case = dir.join("warm-up");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::write(case.join("chunks.json"), "[]").unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    let status = std::process::Command::new(STUB)
        .env_clear()
        .env("GAMELIB_GOG_STUB_CASE", &case)
        .status()
        .expect("the stub did not start");
    assert!(status.success());
}

async fn pause(millis: u64) {
    tokio::time::sleep(Duration::from_millis(millis)).await;
}

async fn within<T>(what: &str, future: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(30), future)
        .await
        .unwrap_or_else(|_| panic!("{what} did not answer within 30s"))
}

fn code_command() -> GogdlCommand {
    GogdlCommand::AuthCode {
        code: Secret::new(MARKER),
    }
}

/// A run whose argv carries a secret leaves no trace of the text in the table while it runs, and none after it ends.
#[tokio::test]
async fn a_secret_in_the_argv_is_never_held_in_the_table() {
    let _one_at_a_time = SERIAL.lock().await;
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let case = silent_case(rig.tmp.path());
    let host = runner_host(&rig, &case);
    let command = code_command();

    let run = run_gogdl(
        &rig.ctx,
        &command,
        options(Duration::from_millis(1500)),
        &host,
        Arc::new(NullSink),
    );
    let peek = async {
        pause(400).await;
        // A record is held while the run is in flight, so the absence below is not vacuous.
        assert_eq!(
            activity_records_live(),
            1,
            "no record while the run is live"
        );
        let dump = activity_table_dump();
        assert!(!dump.contains(MARKER), "the table holds the secret: {dump}");
        assert!(!dump.contains("--code"), "the table holds the argv: {dump}");
    };
    let (answer, ()) = within("the run", async { tokio::join!(run, peek) }).await;
    assert_eq!(
        answer,
        Err(RunError::IdleTimeout("gog_auth:idle-timeout".to_string()))
    );

    let after = activity_table_dump();
    assert!(
        !after.contains(MARKER),
        "the table holds the secret after the run: {after}"
    );
    assert_eq!(
        activity_records_live(),
        0,
        "a record outlived its last caller"
    );
}

/// Two identical unobserved calls share one record; a joined caller that is dropped early leaves the record unfinished,
/// so a third identical call joins the same record (one live record, not two).
#[tokio::test]
async fn a_dropped_joiner_does_not_finish_the_record() {
    let _one_at_a_time = SERIAL.lock().await;
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let case = silent_case(rig.tmp.path());
    let host = runner_host(&rig, &case);
    let command = GogdlCommand::Version;
    let idle = Duration::from_millis(2500);
    let call = || run_gogdl(&rig.ctx, &command, options(idle), &host, Arc::new(NullSink));

    let creator = call();
    let driver = async {
        pause(300).await;
        assert_eq!(
            activity_records_live(),
            1,
            "the creating call has no record"
        );

        // The joined caller is cancelled before the run ends.
        let joiner = call();
        let dropped = tokio::time::timeout(Duration::from_millis(300), joiner).await;
        assert!(
            dropped.is_err(),
            "the joiner answered before it was dropped"
        );
        assert_eq!(
            activity_records_live(),
            1,
            "the joiner made a second record"
        );

        // A third identical call finds the run unfinished and joins its record.
        let third = call();
        tokio::pin!(third);
        let early = tokio::time::timeout(Duration::from_millis(300), &mut third).await;
        assert!(early.is_err(), "the third call answered at once");
        assert_eq!(
            activity_records_live(),
            1,
            "a cancelled joiner finished the record, so the third call started another"
        );
    };
    let (first, ()) = within("the calls", async { tokio::join!(creator, driver) }).await;
    assert_eq!(
        first,
        Err(RunError::IdleTimeout(
            "gog_version:idle-timeout".to_string()
        ))
    );
    assert_eq!(rig.spawn_count(), 1, "the identical calls spawned twice");
    assert_eq!(activity_records_live(), 0);
}

/// A run with a different argv has its own record: the hash tells runs apart as the text did.
#[tokio::test]
async fn runs_with_different_arguments_do_not_share_a_record() {
    let _one_at_a_time = SERIAL.lock().await;
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let case = silent_case(rig.tmp.path());
    let host = runner_host(&rig, &case);
    let idle = Duration::from_millis(1500);

    let version = run_gogdl(
        &rig.ctx,
        &GogdlCommand::Version,
        RunOptions {
            abort_id: Some("gogdl-activity-a".to_string()),
            ..options(idle)
        },
        &host,
        Arc::new(NullSink),
    );
    let auth = run_gogdl(
        &rig.ctx,
        &GogdlCommand::Auth,
        RunOptions {
            abort_id: Some("gogdl-activity-b".to_string()),
            ..options(idle)
        },
        &host,
        Arc::new(NullSink),
    );
    let peek = async {
        pause(400).await;
        assert_eq!(activity_records_live(), 2, "two argv shared one record");
    };
    let (a, b, ()) = within("the runs", async { tokio::join!(version, auth, peek) }).await;
    assert!(matches!(a, Err(RunError::IdleTimeout(_))), "{a:?}");
    assert!(matches!(b, Err(RunError::IdleTimeout(_))), "{b:?}");
    assert_eq!(activity_records_live(), 0);
}
