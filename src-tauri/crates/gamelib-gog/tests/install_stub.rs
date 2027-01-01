//! `gog_install` on a real process (92-21, D-14, D-17): the crate's install op runs `gamelib-gog-stub` through the production
//! seam (`CallRunnerSeam` over `call_runner`, a `SpawnClass::Helper` child) and these tests prove, from outside, what the golden
//! replay cannot: progress that streams to both sinks, an abort that ends the run and leaves no process and no entry, a resume
//! baseline that survives an abort and is cleared by a finished run, and a branch password that appears in the stub's argv
//! after `--password` and nowhere else.
//!
//! The stub is the user's alternative binary, as in `runner_stub.rs`; the case it replays reaches it through the runner host's
//! environment. A test `GogRunner` answers `auth` from 92-05's real `auth-cached` transcript and hands every other run to the
//! real seam, so the only spawn is the download itself: the library holds the title and its install info is cached, so no `info`
//! run is made. A pipe may coalesce chunks, so these tests assert on the final answer and on there being at least one update,
//! never on per-chunk timing.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::RecordingInstallObserver;
use gamelib_engine::testing::{RecordingEmitter, RecordingUi};
use gamelib_gog::command::Secret;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::dispatch;
use gamelib_gog::library::branches::set_branch_password;
use gamelib_gog::library::install_info::install_info_key;
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::progress_sink::progress_for;
use gamelib_gog::runner::{CallRunnerSeam, GogRunner, SeamFuture};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::{Http, HttpError, HttpFuture, Request, Response};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    join_path, run_abort, ExecResult, RunnerCallArgs, RunnerHost,
};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const APP: &str = "1313144493";
const FOLDER: &str = "Hero_of_the_Kingdom_TLT3.app";
const PASSWORD: &str = "pw-PLANTED-21";

/// Answers `auth` from the real transcript (the credentials every install asks first) and runs everything else for real.
struct AuthThenStub {
    real: CallRunnerSeam,
    /// A file written as the download runs, for what the stub cannot write itself.
    writes: Option<PathBuf>,
    /// What the run does to the disk, for the same reason.
    acts: Option<Arc<dyn Fn() + Send + Sync>>,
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
        if let Some(file) = &self.writes {
            std::fs::write(file, "{}").unwrap();
        }
        if let Some(act) = &self.acts {
            act();
        }
        self.real.run(args, host, sink)
    }
}

/// No request leaves the machine.
struct Offline;

impl Http for Offline {
    fn send(&self, _request: Request) -> HttpFuture<'_> {
        Box::pin(async { Err(HttpError::Network("offline test".to_string())) })
    }
}

struct World {
    rig: Rig,
    emitter: Arc<RecordingEmitter>,
    ui: Arc<RecordingUi>,
    log: Arc<RecordingLog>,
}

fn launch(
    root: &Path,
    shutdown: Shutdown,
    log: Arc<dyn LaunchLogSink>,
    emitter: Arc<RecordingEmitter>,
    ui: Arc<RecordingUi>,
) -> Arc<LaunchCtx> {
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            EnginePlatform::Linux,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.to_path_buf(),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            shutdown.clone(),
        )
        .with_fetch(Arc::new(StatusPageUp))
        .with_online(true)
        .with_emitter(emitter)
        .with_ui(ui),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        InfoPlatform::Linux,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.to_path_buf(),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.11.0".to_string(),
        Shutdown::new(),
        Arc::new(Offline),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(log))
}

fn world(shutdown: Shutdown) -> World {
    let home = FakeHome::new("gog-install-stub-");
    let root = home.root().to_path_buf();
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altGogdlBin": STUB } }).to_string(),
    )
    .unwrap();
    let emitter = Arc::new(RecordingEmitter::new());
    let ui = Arc::new(RecordingUi::new());
    let log = Arc::new(RecordingLog::default());
    let launch = launch(&root, shutdown, log.clone(), emitter.clone(), ui.clone());
    let ctx = GogCtx::new(
        launch.clone(),
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Mac,
    )
    .with_runner(Arc::new(AuthThenStub {
        real: CallRunnerSeam::new(launch),
        writes: None,
        acts: None,
    }));
    World {
        rig: Rig {
            home,
            tmp: tempfile::tempdir().unwrap(),
            ctx,
        },
        emitter,
        ui,
        log,
    }
}

/// The capture title in the library, its install info cached under the key the op asks for, and its folder on disk.
fn seed(world: &World) {
    let ctx = &world.rig.ctx;
    let entry = Json::from(json!({
        "runner": "gog",
        "app_name": APP,
        "title": "Capture Title",
        "art_cover": "",
        "art_square": "",
        "folder_name": FOLDER,
        "install": {},
        "is_installed": false,
        "canRunOffline": false
    }));
    cache(ctx, GogCache::Library)
        .unwrap()
        .set("games", Json::Arr(vec![entry]))
        .unwrap();
    let info = Json::from(json!({
        "game": { "app_name": APP, "version": "1.0.12", "buildId": "59717408887793011" },
        "manifest": { "versionEtag": "\"db527b50f7c94def6a59731f9d671e2e\"", "download_size": 462782209 }
    }));
    cache(ctx, GogCache::InstallInfo)
        .unwrap()
        .set(&install_info_key(APP, "osx", "null", None), info)
        .unwrap();
    let plist = games(world).join(FOLDER).join("Contents/Info.plist");
    std::fs::create_dir_all(plist.parent().unwrap()).unwrap();
    std::fs::write(plist, "x").unwrap();
}

fn games(world: &World) -> PathBuf {
    world.rig.home.root().join("Games")
}

fn install_args(world: &World) -> Value {
    json!({
        "appName": APP,
        "path": games(world).to_string_lossy(),
        "platformToInstall": "Mac",
        "installLanguage": "en-US"
    })
}

/// A case directory the stub replays and then holds until it is killed: the real install transcript's chunks, so the run has
/// printed its progress before anything ends it.
fn held_install_case(dir: &Path) -> PathBuf {
    let case = dir.join("held-install");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::copy(
        transcript("install-capture-title").join("chunks.json"),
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

/// A copy of a recorded case whose stub writes the game's manifest once it has replayed, as a real run does.
fn writing_the_manifest(dir: &Path, recorded: &str) -> PathBuf {
    let case = dir.join(format!("{recorded}-writes"));
    std::fs::create_dir_all(&case).unwrap();
    std::fs::copy(
        transcript(recorded).join("chunks.json"),
        case.join("chunks.json"),
    )
    .unwrap();
    let meta = std::fs::read_to_string(transcript(recorded).join("meta.json")).unwrap();
    let mut meta: Value = serde_json::from_str(&meta).unwrap();
    meta["manifest"] = json!(APP);
    std::fs::write(case.join("meta.json"), meta.to_string()).unwrap();
    case
}

async fn wait_for(what: &str, bound: Duration, condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < bound, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn installed(world: &World) -> Vec<Json> {
    match store(&world.rig.ctx, GogStore::Installed)
        .unwrap()
        .get("installed")
    {
        Some(Json::Arr(list)) => list,
        _ => Vec::new(),
    }
}

fn updates(world: &World) -> Vec<Value> {
    world
        .emitter
        .pushed()
        .into_iter()
        .filter(|(channel, _)| channel == "progressUpdate")
        .map(|(_, args)| args[0].clone())
        .collect()
}

/// The tracer (D-14): the real download transcript streams `progressUpdate` to the renderer and one install observer call
/// for each, and the finished install writes one `installed.json` entry.
#[tokio::test]
async fn tracer_install_streams_progress_and_records_the_install() {
    let w = world(Shutdown::new());
    let observed = RecordingInstallObserver::on_this_thread();
    seed(&w);
    let case = writing_the_manifest(w.rig.tmp.path(), "install-capture-title");
    let args = [install_args(&w), w.rig.host(&case)];

    let answer = dispatch("gog_install", &args, &w.rig.ctx).await;

    assert_eq!(answer, Ok(json!({ "status": "done" })));
    assert_eq!(w.rig.spawn_count(), 1, "the cached install info ran gogdl");
    let record = w.rig.recorded();
    let argv: Vec<&str> = record["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(argv[2..6], ["download", APP, "--platform", "osx"]);
    assert_eq!(
        record["gogdlConfigPath"],
        json!(w.rig.ctx.paths.gogdl_config_root.to_string_lossy())
    );

    let sent = updates(&w);
    assert!(!sent.is_empty(), "no progressUpdate reached the renderer");
    for update in &sent {
        assert_eq!(update["appName"], APP);
        assert_eq!(update["runner"], "gog");
        assert_eq!(update["status"], "installing");
    }
    assert_eq!(
        observed.progress_payloads(),
        sent,
        "each update is one observer call, with the same payload"
    );
    let log = w.log.all().join("\n");
    assert!(
        log.contains("Progress for Capture Title: "),
        "the progress line was logged: {log}"
    );

    let entries = installed(&w);
    assert_eq!(entries.len(), 1);
    let entry = entries[0].to_value();
    assert_eq!(entry["appName"], APP);
    assert_eq!(entry["platform"], "osx");
    assert_eq!(entry["version"], "1.0.12");
    assert_eq!(entry["buildId"], "59717408887793011");
    assert_eq!(entry["install_size"], "1 B");
    assert_eq!(entry["pinnedVersion"], false);
    // The production completes the path with `join_path(windows_paths, ..)`, `windows_paths` being whether the context is Windows
    // (this one is a Mac: `/` on every host, as the TS's darwin `path.join` did), not the host's own `Path::join`.
    assert_eq!(
        entry["install_path"],
        json!(join_path(false, &games(&w).to_string_lossy(), FOLDER))
    );
    assert_eq!(
        progress_for(&w.rig.ctx).baseline(APP),
        None,
        "a finished run clears the resume baseline"
    );
    assert_eq!(
        progress_for(&w.rig.ctx).saved_total(APP),
        None,
        "and removes its saved total"
    );
    println!(
        "tracer install observed={} installed={}",
        observed.progress_payloads().len(),
        entries.len()
    );
}

/// A cancel (the abort registry's forward reaches the shared abort table by the app name) ends a held install: the op answers
/// `abort`, writes no entry, the stub process is gone, and the resume baseline the run had folded is kept for the resume.
#[tokio::test]
async fn an_aborted_install_answers_abort_keeps_the_baseline_and_leaves_no_process() {
    let w = world(Shutdown::new());
    seed(&w);
    let case = held_install_case(w.rig.tmp.path());
    let args = [install_args(&w), w.rig.host(&case)];

    let install = dispatch("gog_install", &args, &w.rig.ctx);
    let canceller = async {
        wait_for("the stub to start", Duration::from_secs(30), || {
            w.rig.spawn_count() >= 1
        })
        .await;
        let pid = w.rig.spawned_pids()[0];
        assert!(pid_alive(pid), "the stub is not running before the cancel");
        // The baseline is folded as the transcript's progress lines are read: wait until it is held.
        wait_for("the progress to be read", Duration::from_secs(30), || {
            progress_for(&w.rig.ctx).baseline(APP).is_some()
        })
        .await;
        let started = Instant::now();
        while !run_abort(&w.rig.ctx.launch, APP) {
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "no run to cancel"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        pid
    };
    let (answer, pid) = tokio::join!(install, canceller);

    assert_eq!(answer, Ok(json!({ "status": "abort" })));
    assert!(
        installed(&w).is_empty(),
        "an aborted install records nothing"
    );
    assert_eq!(
        progress_for(&w.rig.ctx).baseline(APP),
        Some(462_782_209.0),
        "an abort keeps the baseline"
    );
    assert_eq!(
        progress_for(&w.rig.ctx).saved_total(APP),
        Some(462_782_209.0),
        "and the baseline is saved, for a resume after a restart"
    );
    wait_for("the stub to end", Duration::from_secs(20), || {
        !pid_alive(pid)
    })
    .await;
}

/// A failed download answers `error` with the runner's text, records nothing and clears the baseline.
#[tokio::test]
async fn a_failed_download_answers_error_records_nothing_and_clears_the_baseline() {
    let w = world(Shutdown::new());
    seed(&w);
    let case = scripted_case(w.rig.tmp.path(), "download-error", "", "disk full\n", 1);
    let args = [install_args(&w), w.rig.host(&case)];

    let answer = dispatch("gog_install", &args, &w.rig.ctx).await;

    assert_eq!(
        answer,
        Ok(json!({ "status": "error", "error": "Process exited with code 1" }))
    );
    assert!(installed(&w).is_empty());
    assert_eq!(progress_for(&w.rig.ctx).baseline(APP), None);
}

/// A download that fails part way keeps the size it had learned, saved: the retry continues it and reports against the
/// whole game (G-93-1).
#[tokio::test]
async fn a_download_that_fails_part_way_keeps_its_saved_size_for_the_retry() {
    let w = world(Shutdown::new());
    seed(&w);
    let report =
        "[PROGRESS] INFO: = Progress: 40.00 400/1000, Running for: 00:00:05, ETA: 00:01:00\n";
    let case = scripted_case(w.rig.tmp.path(), "download-cut", "", report, 1);
    let args = [install_args(&w), w.rig.host(&case)];

    let answer = dispatch("gog_install", &args, &w.rig.ctx).await;

    assert_eq!(
        answer,
        Ok(json!({ "status": "error", "error": "Process exited with code 1" }))
    );
    let progress = progress_for(&w.rig.ctx);
    assert_eq!(progress.baseline(APP), None);
    assert_eq!(progress.saved_total(APP), Some(1000.0));
}

/// T-92-110: the branch password reaches gogdl as the word after `--password` and is in no log line, no frame, no answer and no
/// error.
#[tokio::test]
async fn the_branch_password_reaches_gogdl_only_after_password() {
    let w = world(Shutdown::new());
    let observed = RecordingInstallObserver::on_this_thread();
    // Setting it drops the install info cached for the app, so the seed comes after.
    set_branch_password(&w.rig.ctx, APP, &Secret::new(PASSWORD));
    seed(&w);
    let failing = scripted_case(w.rig.tmp.path(), "failing", "", "boom\n", 1);
    let finished = transcript("install-capture-title");

    for (case, finishes) in [(&failing, false), (&finished, true)] {
        let args = [install_args(&w), w.rig.host(case)];
        let answer = dispatch("gog_install", &args, &w.rig.ctx).await;
        assert!(!format!("{answer:?}").contains(PASSWORD), "{answer:?}");
        assert_eq!(answer.is_ok_and(|a| a["status"] == "done"), finishes);

        let argv: Vec<String> = w.rig.recorded()["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let at = argv
            .iter()
            .position(|word| word == PASSWORD)
            .expect("gogdl was handed the password");
        assert_eq!(argv[at - 1], "--password", "{argv:?}");
        assert_eq!(
            argv.iter().filter(|word| word.contains(PASSWORD)).count(),
            1,
            "{argv:?}"
        );
    }

    let sent = format!(
        "{:?} {:?} {:?}",
        updates(&w),
        observed.progress_payloads(),
        w.ui.events()
    );
    assert!(!sent.contains(PASSWORD), "{sent}");
    let log = w.log.all().join("\n");
    assert!(!log.contains(PASSWORD), "the password reached a log: {log}");
    let entries =
        serde_json::to_string(&installed(&w).iter().map(Json::to_value).collect::<Vec<_>>())
            .unwrap();
    assert!(!entries.contains(PASSWORD), "{entries}");
}

const WRITER_FULL: &str = "Writer exception [Errno 28] No space left on device\n";
const WRITER_FAILED: &str = "[TASK_EXEC] CRITICAL: Task writer failed\n";

/// The capture title recorded as installed, so an update of it runs.
fn seed_installed(world: &World) {
    let record = Json::from(json!({
        "appName": APP,
        "platform": "osx",
        "executable": "",
        "install_path": join_path(false, &games(world).to_string_lossy(), FOLDER),
        "install_size": "1 B",
        "is_dlc": false,
        "version": "1.0.11",
        "buildId": "1",
        "language": "en-US",
        "versionEtag": ""
    }));
    store(&world.rig.ctx, GogStore::Installed)
        .unwrap()
        .set("installed", Json::Arr(vec![record]))
        .unwrap();
    refresh_installed(&world.rig.ctx);
}

fn installed_values(world: &World) -> Vec<Value> {
    installed(world).iter().map(Json::to_value).collect()
}

/// A full disk is a failure with that cause, at exit 0 too and wherever in a long output the lines stand; nothing is recorded.
#[tokio::test]
async fn a_full_disk_fails_an_install_and_an_update_and_names_the_cause() {
    let chatter = "[PROGRESS] INFO: still going\n".repeat(600 * 1024 / 29 + 1);
    let long = format!("{WRITER_FAILED}{chatter}");
    let preflight = "Unable to proceed, Not enough disk space\n";
    let cases: [(&str, &str, &str, i64, &str); 4] = [
        (
            "full",
            WRITER_FULL,
            WRITER_FAILED,
            0,
            "gogdl reported a failed download",
        ),
        (
            "full-early",
            WRITER_FULL,
            &long,
            0,
            "gogdl reported a failed download",
        ),
        // gogdl 1.4.1 no longer ends a failed run at exit 0.
        (
            "full-exit-1",
            WRITER_FULL,
            WRITER_FAILED,
            1,
            "Process exited with code 1",
        ),
        ("preflight", preflight, "", 2, "Process exited with code 2"),
    ];
    for (name, stdout, stderr, code, error) in cases {
        let w = world(Shutdown::new());
        seed(&w);
        let case = scripted_case(w.rig.tmp.path(), name, stdout, stderr, code);

        let answer = dispatch(
            "gog_install",
            &[install_args(&w), w.rig.host(&case)],
            &w.rig.ctx,
        )
        .await;
        assert_eq!(
            answer,
            Ok(json!({ "status": "error", "error": error, "cause": "diskFull" })),
            "{name}"
        );
        assert!(installed(&w).is_empty(), "{name}");

        seed_installed(&w);
        let before = installed_values(&w);
        let args = [json!(APP), Value::Null, w.rig.host(&case)];
        let answer = dispatch("gog_update", &args, &w.rig.ctx).await;
        assert_eq!(
            answer,
            Ok(json!({ "status": "error", "cause": "diskFull" })),
            "{name}"
        );
        assert_eq!(installed_values(&w), before, "{name}");
        assert_eq!(w.rig.spawn_count(), 2, "{name}: both runs were gogdl's");
    }
}

/// A gogdl that ends at exit 0 without printing a word did nothing (Empire Earth, 2026-12-25: a resumed download that was over
/// in 3 s). It is a failure, nothing is recorded, and the saved size stays for the retry.
#[tokio::test]
async fn a_run_that_printed_nothing_fails_an_install_and_an_update() {
    let w = world(Shutdown::new());
    seed(&w);
    let case = scripted_case(w.rig.tmp.path(), "silent", "", "", 0);

    let answer = dispatch(
        "gog_install",
        &[install_args(&w), w.rig.host(&case)],
        &w.rig.ctx,
    )
    .await;
    assert_eq!(
        answer,
        Ok(json!({ "status": "error", "error": "gogdl ended without doing anything" }))
    );
    assert!(installed(&w).is_empty());

    seed_installed(&w);
    let before = installed_values(&w);
    let args = [json!(APP), Value::Null, w.rig.host(&case)];
    let answer = dispatch("gog_update", &args, &w.rig.ctx).await;
    assert_eq!(answer, Ok(json!({ "status": "error" })));
    assert_eq!(installed_values(&w), before);
    assert_eq!(w.rig.spawn_count(), 2, "both runs were gogdl's");
}

/// A run the user ended is an abort with no cause, whatever it had printed.
#[tokio::test]
async fn a_cancelled_run_on_a_full_disk_is_still_an_abort() {
    let w = world(Shutdown::new());
    seed(&w);
    let case = scripted_case(w.rig.tmp.path(), "held-full", WRITER_FULL, WRITER_FAILED, 0);
    std::fs::write(
        case.join("meta.json"),
        json!({ "hold": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    let args = [install_args(&w), w.rig.host(&case)];

    let install = dispatch("gog_install", &args, &w.rig.ctx);
    let canceller = async {
        wait_for("the lines to be logged", Duration::from_secs(30), || {
            w.log.all().join("\n").contains("Task writer failed")
        })
        .await;
        assert!(run_abort(&w.rig.ctx.launch, APP));
    };
    let (answer, ()) = tokio::join!(install, canceller);

    assert_eq!(answer, Ok(json!({ "status": "abort" })));
    assert!(installed(&w).is_empty());
}

/// gogdl prints no success line: the manifest it writes during the run is the proof, and a run without it is recorded but
/// not confirmed.
#[tokio::test]
async fn an_install_is_confirmed_by_the_manifest_gogdl_writes() {
    for (writes, expected) in [
        (true, json!({ "status": "done" })),
        (false, json!({ "status": "done", "unconfirmed": true })),
    ] {
        let w = world(Shutdown::new());
        seed(&w);
        let case = if writes {
            writing_the_manifest(w.rig.tmp.path(), "install-capture-title")
        } else {
            transcript("install-capture-title")
        };

        let answer = dispatch(
            "gog_install",
            &[install_args(&w), w.rig.host(&case)],
            &w.rig.ctx,
        )
        .await;

        assert_eq!(answer, Ok(expected), "writes: {writes}");
        assert_eq!(installed(&w).len(), 1, "writes: {writes}");
    }
}

/// A native Linux build's manifest is in the install folder, and it is the one that confirms it.
#[tokio::test]
async fn a_native_linux_install_is_confirmed_by_the_manifest_in_its_folder() {
    for (writes, expected) in [
        (true, json!({ "status": "done" })),
        (false, json!({ "status": "done", "unconfirmed": true })),
    ] {
        let mut w = world(Shutdown::new());
        seed(&w);
        let info = Json::from(json!({
            "game": { "app_name": APP, "version": "1.0.12", "buildId": "1" },
            "manifest": { "versionEtag": "", "download_size": 1 }
        }));
        cache(&w.rig.ctx, GogCache::InstallInfo)
            .unwrap()
            .set(&install_info_key(APP, "linux", "null", None), info)
            .unwrap();
        let file = games(&w).join(FOLDER).join(".gogdl-linux-manifest");
        w.rig.ctx = w.rig.ctx.clone().with_runner(Arc::new(AuthThenStub {
            real: CallRunnerSeam::new(w.rig.ctx.launch.clone()),
            writes: writes.then_some(file),
            acts: None,
        }));
        let case = scripted_case(w.rig.tmp.path(), "linux", "", "[LINUX] INFO: done\n", 0);
        let mut args = install_args(&w);
        args["platformToInstall"] = json!("Linux");

        let answer = dispatch("gog_install", &[args, w.rig.host(&case)], &w.rig.ctx).await;

        assert_eq!(answer, Ok(expected), "writes: {writes}");
        assert_eq!(installed_values(&w)[0]["platform"], "linux");
    }
}

/// GOG as an update of a native Linux game sees it: the product answer and the owned products, both only for a signed-in
/// request, as gogdl's are.
struct Gog {
    product: Option<(u16, Value)>,
    owned: Value,
}

impl Http for Gog {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        let signed_in = request
            .headers
            .iter()
            .any(|(name, value)| name == "Authorization" && value.starts_with("Bearer "));
        let answer = if request.url.starts_with("https://api.gog.com/products/") {
            self.product.clone()
        } else if request.url == "https://embed.gog.com/user/data/games" && signed_in {
            Some((200, json!({ "owned": self.owned })))
        } else {
            None
        };
        Box::pin(async move {
            let (status, body) = answer.ok_or(HttpError::Network("no answer".to_string()))?;
            Ok(Response {
                status,
                headers: Vec::new(),
                body: body.to_string().into_bytes(),
            })
        })
    }
}

const OLD_ETAG: &str = "\"c6f2f9788ee6b754796be428c6490d16\"";
const NEWEST_ETAG: &str = "\"6174a0389dd822ae9061f14e341cbcd6\"";

/// GOG with two builds: the build list, and a manifest for the newest one, which is all an update check asks for.
struct TwoBuilds;

impl Http for TwoBuilds {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        let manifest = request.url == "https://cdn.test/newest";
        let builds = request.url.contains("/builds?");
        Box::pin(async move {
            if !manifest && !builds {
                return Err(HttpError::Network("no answer".to_string()));
            }
            let body = json!({ "items": [
                { "build_id": "2", "branch": null, "urls": [{ "url": "https://cdn.test/newest" }] },
                { "build_id": "1", "branch": null, "urls": [{ "url": "https://cdn.test/old" }] }
            ] });
            Ok(Response {
                status: 200,
                headers: vec![("etag".to_string(), NEWEST_ETAG.to_string())],
                body: body.to_string().into_bytes(),
            })
        })
    }
}

/// A change to an older build records that build's own etag, so its update is still on offer; the newest build's etag made
/// the game look up to date (Racine 1.0.3, 2026-12-31). An update that names no build records the newest one's.
#[tokio::test]
async fn a_change_to_an_older_build_is_still_offered_its_update() {
    for (build, etag, offered) in [
        (
            Some("1"),
            OLD_ETAG,
            json!([{ "appName": APP, "target": NEWEST_ETAG }]),
        ),
        (None, NEWEST_ETAG, json!([])),
    ] {
        let mut w = world(Shutdown::new());
        seed(&w);
        seed_installed(&w);
        w.rig.ctx = w.rig.ctx.clone().with_http(Arc::new(TwoBuilds));
        store(&w.rig.ctx, GogStore::Config)
            .unwrap()
            .set("isLoggedIn", Json::Bool(true))
            .unwrap();
        let info = Json::from(json!({
            "game": { "app_name": APP, "version": "1.0.3", "buildId": build.unwrap_or("2") },
            "manifest": { "versionEtag": etag, "download_size": 1 }
        }));
        cache(&w.rig.ctx, GogCache::InstallInfo)
            .unwrap()
            .set(&install_info_key(APP, "osx", "null", build), info)
            .unwrap();
        let case = writing_the_manifest(w.rig.tmp.path(), "update-capture-title");
        let overwrites = build.map_or(Value::Null, |b| json!({ "build": b }));

        let args = [json!(APP), overwrites, w.rig.host(&case)];
        let answer = dispatch("gog_update", &args, &w.rig.ctx).await;
        assert_eq!(answer, Ok(json!({ "status": "done" })), "{build:?}");
        assert_eq!(installed_values(&w)[0]["versionEtag"], etag, "{build:?}");

        let args = [w.rig.host(&case)];
        let listed = dispatch("gog_list_updateable", &args, &w.rig.ctx).await;
        assert_eq!(listed, Ok(offered), "{build:?}");
    }
}

/// gogdl deletes the files of a native Linux game when GOG answers it an error, so it is started only once GOG answers
/// the game data, and the owned products when the game has DLC.
#[tokio::test]
async fn a_linux_update_does_not_start_gogdl_unless_gog_answers() {
    let product = json!({ "downloads": { "installers": [{ "os": "linux", "language": "en", "version": "2" }] } });
    let windows_only =
        json!({ "downloads": { "installers": [{ "os": "windows", "version": "2" }] } });
    let ok = Some((200, product));
    let cases = [
        ("answered", ok.clone(), json!([1]), true, true),
        ("no DLC, so not asked", ok.clone(), json!([]), false, true),
        ("nothing owned", ok.clone(), json!([]), true, false),
        ("no owned list", ok, Value::Null, true, false),
        (
            "server error",
            Some((500, json!({}))),
            json!([1]),
            false,
            false,
        ),
        (
            "signed out",
            Some((401, json!({}))),
            json!([1]),
            false,
            false,
        ),
        ("no connection", None, json!([1]), false, false),
        (
            "no Linux build",
            Some((200, windows_only)),
            json!([1]),
            false,
            false,
        ),
        (
            "not JSON data",
            Some((200, json!("oops"))),
            json!([1]),
            false,
            false,
        ),
    ];
    for (name, product, owned, dlc, starts) in cases {
        let mut w = world(Shutdown::new());
        seed(&w);
        seed_installed(&w);
        let mut record = installed_values(&w)[0].clone();
        record["platform"] = json!("linux");
        record["installedWithDLCs"] = json!(dlc);
        store(&w.rig.ctx, GogStore::Installed)
            .unwrap()
            .set("installed", Json::Arr(vec![Json::from(record)]))
            .unwrap();
        refresh_installed(&w.rig.ctx);
        w.rig.ctx = w
            .rig
            .ctx
            .clone()
            .with_http(Arc::new(Gog { product, owned }));
        let before = installed_values(&w);
        let case = scripted_case(w.rig.tmp.path(), "linux", "", "[LINUX] INFO: done\n", 0);
        let args = [json!(APP), Value::Null, w.rig.host(&case)];

        let answer = dispatch("gog_update", &args, &w.rig.ctx).await.unwrap();

        if starts {
            assert_eq!(answer["status"], "done", "{name}");
            assert_eq!(w.rig.spawn_count(), 1, "{name}");
            assert_eq!(installed_values(&w)[0]["version"], "2", "{name}");
        } else {
            assert_eq!(answer, json!({ "status": "error" }), "{name}");
            assert_eq!(w.rig.spawn_count(), 0, "{name}: gogdl was not started");
            assert_eq!(installed_values(&w), before, "{name}");
            assert!(
                w.log.all().join("\n").contains("are left as they are"),
                "{name}"
            );
        }
    }
}

/// GOG answers GameLib and then answers gogdl an error: gogdl deletes the game and writes an empty manifest. Every file is
/// put back, the update fails, and nothing is recorded.
#[tokio::test]
async fn a_game_gogdl_deleted_in_a_linux_update_is_put_back() {
    let lost = "[LINUX] ERROR: Could not fetch game data. Check your connection or auth.\n";
    let later = format!("{lost}[PROGRESS] INFO: = Downloaded: 0.00 MiB, Written: 0.00 MiB\n");
    for (name, stderr) in [
        ("reported", lost),
        ("progress after it", &later),
        ("silent", "[LINUX] INFO: done\n"),
    ] {
        let mut w = world(Shutdown::new());
        seed(&w);
        seed_installed(&w);
        let mut record = installed_values(&w)[0].clone();
        record["platform"] = json!("linux");
        store(&w.rig.ctx, GogStore::Installed)
            .unwrap()
            .set("installed", Json::Arr(vec![Json::from(record)]))
            .unwrap();
        refresh_installed(&w.rig.ctx);
        let folder = games(&w).join(FOLDER);
        let game = folder.join("game/a.bin");
        std::fs::create_dir_all(game.parent().unwrap()).unwrap();
        std::fs::write(&game, "a").unwrap();
        let manifest = folder.join(".gogdl-linux-manifest");
        let listing = json!({ "files": [{ "file_name": "data/noarch/game/a.bin", "crc32": 1 }] });
        std::fs::write(&manifest, listing.to_string()).unwrap();
        let (gone, emptied) = (game.clone(), manifest.clone());
        w.rig.ctx = w
            .rig
            .ctx
            .clone()
            .with_http(Arc::new(Gog {
                product: Some((
                    200,
                    json!({ "downloads": { "installers": [{ "os": "linux", "version": "2" }] } }),
                )),
                owned: json!([1]),
            }))
            .with_runner(Arc::new(AuthThenStub {
                real: CallRunnerSeam::new(w.rig.ctx.launch.clone()),
                writes: None,
                acts: Some(Arc::new(move || {
                    std::fs::remove_file(&gone).unwrap();
                    std::fs::write(&emptied, r#"{"files": []}"#).unwrap();
                })),
            }));
        let before = installed_values(&w);
        let case = scripted_case(w.rig.tmp.path(), "linux", "", stderr, 0);
        let args = [json!(APP), Value::Null, w.rig.host(&case)];

        let answer = dispatch("gog_update", &args, &w.rig.ctx).await;

        assert_eq!(answer, Ok(json!({ "status": "error" })), "{name}");
        assert_eq!(std::fs::read_to_string(&game).unwrap(), "a", "{name}");
        assert_eq!(
            std::fs::read_to_string(&manifest).unwrap(),
            listing.to_string(),
            "{name}"
        );
        assert!(!folder.join(".gamelib-update-keep").exists(), "{name}");
        assert_eq!(installed_values(&w), before, "{name}");
    }
}
