//! The process-wide shutdown token ends a repair in flight and leaves no orphan (92-23, T-92-128, D-17).
//!
//! `SpecProcRunner` (what the runner spawns through) watches `gamelib_core::shutdown::global()`, and a cancelled token cannot
//! be reset, so this is the only test of this binary (the same reason as `shutdown_install_stub.rs`; the repair tests that need
//! a live process and the abort id are in `lifecycle_stub.rs`). The test holds a real `gamelib-gog-stub` repair in flight,
//! begins the exit drain the way `run_exit` does, and proves from outside that `gog_repair` answered inside the drain bound,
//! every registrant (the op's, the runner's) was released in time, and the stub process no longer exists.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_gog::dispatch;
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::runner::{CallRunnerSeam, GogRunner, SeamFuture};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_store::json::Json;
use serde_json::{json, Value};

const APP: &str = "1313144493";
const FOLDER: &str = "Hero_of_the_Kingdom_TLT3.app";

/// Answers `auth` from the real transcript and runs everything else for real.
struct AuthThenStub {
    real: CallRunnerSeam,
}

impl GogRunner for AuthThenStub {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        if args.command_parts.get(2).map(String::as_str) == Some("auth") {
            return Box::pin(async {
                let chunks: Value = serde_json::from_str(
                    &std::fs::read_to_string(transcript("auth-cached").join("chunks.json"))
                        .unwrap(),
                )
                .unwrap();
                let stdout: String = chunks
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|c| c["pipe"] == "stdout")
                    .map(|c| c["text"].as_str().unwrap())
                    .collect();
                ExecResult {
                    stdout: stdout.trim().to_string(),
                    stderr: String::new(),
                    full_command: String::new(),
                    error: None,
                    abort: None,
                }
            });
        }
        self.real.run(args, host, sink)
    }
}

/// The real repair transcript's chunks, then held until killed.
fn held_repair_case(dir: &Path) -> PathBuf {
    let case = dir.join("held-repair");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::copy(
        transcript("repair-capture-title").join("chunks.json"),
        case.join("chunks.json"),
    )
    .unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "hold": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

#[tokio::test]
async fn shutdown_a_repair_in_flight_ends_with_the_token_and_leaves_no_orphan() {
    let rig = Rig::with_shutdown(global().clone());
    let ctx = rig.ctx.clone().with_runner(Arc::new(AuthThenStub {
        real: CallRunnerSeam::new(rig.ctx.launch.clone()),
    }));
    // The capture title is installed, so the repair is the only spawn besides the auth the test answers.
    let install_path = rig.home.root().join("Games").join(FOLDER);
    let record = json!({
        "platform": "osx", "executable": "", "install_path": install_path.to_string_lossy(),
        "install_size": "1 GB", "is_dlc": false, "version": "1.0.12", "appName": APP,
        "installedDLCs": [], "language": "en-US", "buildId": "59717408887793011"
    });
    store(&ctx, GogStore::Installed)
        .unwrap()
        .set("installed", Json::from(json!([record])))
        .unwrap();
    let entry = Json::from(json!({
        "runner": "gog", "app_name": APP, "title": "Capture Title", "art_cover": "", "art_square": "",
        "folder_name": FOLDER, "install": {}, "is_installed": false, "canRunOffline": false
    }));
    cache(&ctx, GogCache::Library)
        .unwrap()
        .set("games", Json::Arr(vec![entry]))
        .unwrap();
    refresh_installed(&ctx);
    let case = held_repair_case(rig.tmp.path());
    let args = [json!(APP), rig.host(&case)];

    let repair = dispatch("gog_repair", &args, &ctx);
    let driver = async {
        let waited = Instant::now();
        while rig.spawn_count() < 1 {
            assert!(
                waited.elapsed() < Duration::from_secs(30),
                "the stub never started"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let pid = rig.spawned_pids()[0];
        assert!(pid_alive(pid), "the stub is not running before the exit");
        let started = Instant::now();
        // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
        let still_held =
            tokio::task::spawn_blocking(|| global().drain(ExitBudget::DEFAULT.drain_budget()))
                .await
                .unwrap();
        (pid, still_held, started.elapsed())
    };
    let (answer, (pid, still_held, elapsed)) = tokio::join!(repair, driver);

    assert_eq!(answer, Err("gog_repair:shutdown".to_string()));
    assert!(
        still_held.is_empty(),
        "work was still registered at the exit deadline: {still_held:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");
    // No orphan: the helper's process is gone once the exit drain finished.
    let waited = Instant::now();
    while pid_alive(pid) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "the stub (pid {pid}) outlived the shutdown"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Once shutdown has begun an op starts no work at all: no second spawn.
    let late = dispatch("gog_repair", &args, &ctx).await;
    assert_eq!(late, Err("gog_repair:shutdown".to_string()));
    assert_eq!(rig.spawn_count(), 1);
}
