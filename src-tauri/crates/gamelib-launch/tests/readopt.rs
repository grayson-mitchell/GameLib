//! The launch record and the funnel session it hangs on (88.3-07, D-08): the reader's refusals, the five launch
//! sites finding their funnel session from the `{ runner, key }` they register under, and the member snapshot a
//! Wine-shaped launch (the leader exits, the group lives) keeps in its record.
//!
//! Every run is on a fresh `FakeHome`; every wait polls to a deadline.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::funnel::log::END_OF_LOG;
use gamelib_launch::funnel::playtime::iso_string;
use gamelib_launch::funnel::session::{SessionFacts, SessionGuard};
use gamelib_launch::game::capture::{
    capture_file, capture_file_labelled, capture_files_of_launch, create_capture,
};
use gamelib_launch::game::followed::{
    followed_games, followed_path, write_followed, FollowedGame, FOLLOWED_VERSION,
};
use gamelib_launch::game::owed::{owed_path, owed_scripts, write_owed, OwedScript, OWED_VERSION};
use gamelib_launch::game::readopt::{
    announce, start, start_bounded, start_with_host, READOPT_RECORD_CAP, RE_ADOPTED_LINE,
    RE_ADOPTED_RESUMED_LINE,
};
use gamelib_launch::game::record::{
    read_record, record_path, remove_record, write_atomic, LaunchRecord, RecordError, RecordMember,
    RecordState, RECORD_MAX_BYTES, RECORD_VERSION,
};
use gamelib_launch::game::registry::RunIds;
use gamelib_launch::prepare::dialogs::testing::ScriptedDialogs;
use gamelib_launch::runner::call_runner::{
    call_runner, call_runner_opening_app, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::script::{ScriptRunArgs, ScriptStage};
use gamelib_launch::runner::stream::{LaunchLogSink, NullSink};
use gamelib_launch::runner::wine_command::run_prepared_game_for_test;
use gamelib_launch::runner::RunnerName;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_proc::kill_tree::kill_game_tree;
use gamelib_proc::probe;
use gamelib_proc::{spawn_game_tracked, GameHandle};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::command::PreparedWine;

const STUB: &str = env!("CARGO_BIN_EXE_gamelib-launch-stub-game");
const LIMIT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(50);

async fn wait_async(what: &str, mut pred: impl FnMut() -> bool) {
    let deadline = Instant::now() + LIMIT;
    loop {
        if pred() {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        tokio::time::sleep(POLL).await;
    }
}

/// Ends the game trees it was handed when dropped, on pass or panic.
struct Strays(Vec<(u32, Option<u64>)>);

impl Strays {
    fn add(&mut self, pid: u32) {
        self.0.push((pid, probe::start_time(pid)));
    }
}

impl Drop for Strays {
    fn drop(&mut self) {
        for (pid, stamp) in &self.0 {
            if let Some(stamp) = stamp {
                let _ = kill_game_tree(*pid, *stamp, Duration::from_millis(500));
            }
        }
    }
}

fn host_platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(windows) {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

fn info_platform() -> InfoPlatform {
    if cfg!(target_os = "macos") {
        InfoPlatform::Mac
    } else if cfg!(windows) {
        InfoPlatform::Windows
    } else {
        InfoPlatform::Linux
    }
}

fn app_folder(home: &FakeHome) -> PathBuf {
    home.root().join(".config").join("GameLib")
}

fn ctx_over(home: &FakeHome) -> LaunchCtx {
    ctx_with(home, None)
}

/// [`ctx_over`] with the emitter the renderer's pushes go to.
fn ctx_with(home: &FakeHome, emitter: Option<Arc<dyn FrontendEmitter>>) -> LaunchCtx {
    let root = home.root();
    let app_folder = app_folder(home);
    let mut engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        host_platform(),
        EnginePaths {
            tools_path: app_folder.join("tools"),
            user_data: root.join("userdata"),
            app_folder: app_folder.clone(),
            user_home: root.to_path_buf(),
            temp: root.join("tmp"),
        },
        Shutdown::new(),
    )
    .with_proc(Arc::new(gamelib_proc::SpecProcRunner));
    if let Some(emitter) = emitter {
        engine = engine.with_emitter(emitter);
    }
    let engine = Arc::new(engine);
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "0.0.0",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), app_folder.join("tools")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform(),
        InfoPaths {
            app_folder: app_folder.clone(),
            user_data: app_folder,
            temp: root.join("tmp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    LaunchCtx::new(engine, knownfix, wine, info)
}

/// The game's own pid, once the stub has published its pid file (it does so a moment after it starts).
async fn first_pid(file: &Path) -> u32 {
    let mut found = None;
    wait_async("the game's pid file", || {
        found = std::fs::read_to_string(file)
            .ok()
            .and_then(|text| text.lines().next().and_then(|l| l.trim().parse().ok()));
        found.is_some()
    })
    .await;
    found.expect("the game's pid")
}

fn sample() -> LaunchRecord {
    LaunchRecord {
        version: RECORD_VERSION,
        runner: "sideload".to_string(),
        app_name: "alpha".to_string(),
        pid: 4242,
        stamp: 99,
        pgid: 4242,
        members: vec![RecordMember {
            pid: 4243,
            stamp: 100,
        }],
        launch_started_at_ms: 1,
        start_playing_at_ms: 2,
        state: RecordState::Running,
        killed_at_ms: None,
        after_script: None,
        capture_offset: None,
        opened_app: None,
    }
}

/// Writes `value` as the record file, mode 0600 on unix, and answers its path.
fn plant(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("plant");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("mode");
    }
    path
}

// ---------------------------------------------------------------------------------------------
// The reader's five refusals
// ---------------------------------------------------------------------------------------------

#[test]
fn a_good_record_reads_back_exactly() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = record_path(dir.path(), RunnerName::Sideload, "alpha");
    write_atomic(&path, &sample()).expect("writes");
    let read = read_record(&path).expect("a record this build wrote reads");
    assert_eq!((read.pid, read.stamp, read.pgid), (4242, 99, 4242));
    assert_eq!(read.state, RecordState::Running);
}

#[cfg(unix)]
#[test]
fn the_reader_refuses_a_symlink_and_touches_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let real = dir.path().join("real.json");
    std::fs::write(&real, serde_json::to_vec(&sample()).expect("json")).expect("real");
    let link = dir.path().join("link.json");
    std::os::unix::fs::symlink(&real, &link).expect("symlink");
    assert_eq!(read_record(&link).err(), Some(RecordError::NotRegular));
    assert!(
        real.exists() && link.symlink_metadata().is_ok(),
        "nothing was touched"
    );
}

#[test]
fn the_reader_refuses_a_file_over_64_kib() {
    let dir = tempfile::tempdir().expect("tempdir");
    let big = vec![b' '; RECORD_MAX_BYTES as usize + 1];
    let path = plant(dir.path(), "big.json", &big);
    assert_eq!(read_record(&path).err(), Some(RecordError::TooLarge));
    assert!(path.exists());
}

#[cfg(unix)]
#[test]
fn the_reader_refuses_a_record_readable_by_others() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let path = plant(
        dir.path(),
        "open.json",
        &serde_json::to_vec(&sample()).expect("json"),
    );
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("mode");
    assert_eq!(read_record(&path).err(), Some(RecordError::Insecure));
    assert!(path.exists());
}

#[test]
fn the_reader_refuses_an_unknown_field() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut value = serde_json::to_value(sample()).expect("value");
    value["surprise"] = serde_json::json!(true);
    let path = plant(
        dir.path(),
        "extra.json",
        &serde_json::to_vec(&value).expect("json"),
    );
    assert_eq!(read_record(&path).err(), Some(RecordError::Decode));
    assert!(path.exists());
}

#[test]
fn the_reader_refuses_a_wrong_version() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut value = serde_json::to_value(sample()).expect("value");
    value["version"] = serde_json::json!(RECORD_VERSION + 1);
    let path = plant(
        dir.path(),
        "newer.json",
        &serde_json::to_vec(&value).expect("json"),
    );
    assert_eq!(read_record(&path).err(), Some(RecordError::Version));
    // A removal takes a regular file only: the one computed path, never a folder.
    assert!(remove_record(&path).is_ok());
    assert_eq!(remove_record(dir.path()), Err(RecordError::NotRegular));
    assert!(dir.path().exists());
}

/// A record written before `captureOffset` existed (version 1) still reads, as a version-2 record with no offset:
/// it gets the D-09 fallback and is not resumed from 0.
#[test]
fn a_version_1_record_reads_with_no_capture_offset() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut value = serde_json::to_value(sample()).expect("value");
    let object = value.as_object_mut().expect("object");
    object.remove("captureOffset");
    object.insert("version".to_string(), serde_json::json!(1));
    let path = plant(
        dir.path(),
        "v1.json",
        &serde_json::to_vec(&value).expect("json"),
    );
    let read = read_record(&path).expect("a version-1 record reads");
    assert_eq!(read.version, RECORD_VERSION);
    assert_eq!(read.capture_offset, None);
    // Even a version-1 file that somehow carries an offset is not trusted for one.
    value["captureOffset"] = serde_json::json!(99);
    let path = plant(
        dir.path(),
        "v1-offset.json",
        &serde_json::to_vec(&value).expect("json"),
    );
    assert_eq!(read_record(&path).expect("reads").capture_offset, None);
}

/// A version-2 record carries its offset through the file.
#[test]
fn a_capture_offset_round_trips_through_the_record_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = record_path(dir.path(), RunnerName::Sideload, "alpha");
    let mut record = sample();
    record.capture_offset = Some(1234);
    write_atomic(&path, &record).expect("writes");
    assert_eq!(
        read_record(&path).expect("reads").capture_offset,
        Some(1234)
    );
}

// ---------------------------------------------------------------------------------------------
// The five launch sites find their funnel session
// ---------------------------------------------------------------------------------------------

fn begin(ctx: &LaunchCtx, home: &FakeHome, runner: RunnerName, app: &str) -> SessionGuard {
    ctx.sessions.begin(SessionFacts {
        runner,
        app_name: app.to_string(),
        launch_started_at_ms: 10,
        start_playing_at_ms: 20,
        after_script: None,
        record_path: record_path(&app_folder(home), runner, app),
        on_quit: None,
    })
}

/// The call a store launch site makes, with only the identity fields set the way the site sets them.
fn site_call(
    runner: RunnerName,
    abort_id: Option<&str>,
    track_key: Option<&str>,
    stub_args: &[&str],
) -> RunnerCallArgs {
    RunnerCallArgs {
        stream_id: String::new(),
        command_parts: stub_args.iter().map(|a| (*a).to_string()).collect(),
        runner: RunnerProps {
            name: runner,
            bin: STUB.to_string(),
            dir: None,
            log_prefix: "Backend".to_string(),
        },
        env: Default::default(),
        wrappers: Vec::new(),
        log_message_prefix: None,
        log_targets: Vec::new(),
        log_sanitizer: None,
        abort_id: abort_id.map(str::to_string),
        track_key: track_key.map(str::to_string),
        cwd: None,
        skip_error_handler: false,
        observe: true,
        spawn_class: SpawnClassArg::Game,
        game_program: None,
    }
}

/// Runs one call of a launch site under a session of the funnel's runner and proves the record is written for
/// that very game while it runs, and not for any other session.
async fn a_site_finds_its_session(
    runner: RunnerName,
    abort_id: Option<&str>,
    track_key: Option<&str>,
) {
    let home = FakeHome::new("readopt-site-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    let app = "siteapp";
    let _own = begin(&ctx, &home, runner, app);
    // A session of another game never gets this run's record.
    let _other = begin(&ctx, &home, runner, "otherapp");
    let pids_file = home.root().join("pids.txt");
    let pids = pids_file.to_string_lossy().into_owned();
    let call = site_call(
        runner,
        abort_id,
        track_key,
        &["game", "--pids", &pids, "--exit-after-ms", "1200"],
    );
    let run = {
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let host = RunnerHost {
                env: BTreeMap::new(),
                path: String::new(),
            };
            call_runner(&ctx, call, &host, Arc::new(NullSink)).await
        })
    };
    let path = record_path(&app_folder(&home), runner, app);
    wait_async("the site's record", || read_record(&path).is_ok()).await;
    let pid = first_pid(&pids_file).await;
    strays.add(pid);
    let record = read_record(&path).expect("record");
    assert_eq!(record.pid, pid, "{runner:?}: the record names this game");
    assert_eq!(record.runner, runner.as_str());
    assert_eq!(record.app_name, app);
    assert!(
        !record_path(&app_folder(&home), runner, "otherapp").exists(),
        "{runner:?}: another session's record was written"
    );
    let result = tokio::time::timeout(LIMIT, run)
        .await
        .expect("the run settles")
        .expect("task");
    assert_eq!(result.error, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_legendary_site_finds_its_session() {
    // `runRunnerCommand(command, { abortId: this.appName, spawnClass: 'game' })`: no trackKey.
    a_site_finds_its_session(RunnerName::Legendary, Some("siteapp"), None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_gog_site_finds_its_session() {
    // `runRunnerCommand(commandParts, { abortId: this.id, spawnClass: 'game' })`: no trackKey.
    a_site_finds_its_session(RunnerName::Gog, Some("siteapp"), None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_nile_site_finds_its_session() {
    // `runRunnerCommand(commandParts, { abortId: this.id, spawnClass: 'game' })`: no trackKey.
    a_site_finds_its_session(RunnerName::Nile, Some("siteapp"), None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sideload_native_site_finds_its_session() {
    // `callRunner(extraArgs, { name: runner, ... }, { trackKey: appName, spawnClass: 'game' })`: no abortId.
    a_site_finds_its_session(RunnerName::Sideload, None, Some("siteapp")).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sideload_wine_site_finds_its_session() {
    // `runWineCommand({ options: { trackKey: appName, spawnClass: 'game' } })` registers under the runner `wine`.
    let home = FakeHome::new("readopt-wine-site-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    let app = "siteapp";
    let _own = begin(&ctx, &home, RunnerName::Sideload, app);
    let pids_file = home.root().join("pids.txt");
    let prepared = PreparedWine {
        program: STUB.to_string(),
        argv: vec![
            "game".to_string(),
            "--pids".to_string(),
            pids_file.to_string_lossy().into_owned(),
            "--exit-after-ms".to_string(),
            "1200".to_string(),
        ],
        env: Vec::new(),
        cwd: None,
        header_bin: STUB.to_string(),
        header_parts: String::new(),
        debug_parts: Vec::new(),
        wineserver: None,
        wait: false,
        wine_prefix: String::new(),
    };
    let run = {
        let ctx = ctx.clone();
        tokio::spawn(async move { run_prepared_game_for_test(&ctx, &prepared, app).await })
    };
    let path = record_path(&app_folder(&home), RunnerName::Sideload, app);
    wait_async("the wine site's record", || read_record(&path).is_ok()).await;
    let pid = first_pid(&pids_file).await;
    strays.add(pid);
    let record = read_record(&path).expect("record");
    assert_eq!(record.pid, pid);
    assert_eq!(record.runner, "sideload", "the funnel's runner, not `wine`");
    assert_eq!(record.app_name, app);
    let capture = capture_file_labelled(&app_folder(&home), "wine", app);
    assert!(
        capture.exists(),
        "the capture file lives while the game runs"
    );
    tokio::time::timeout(LIMIT, run)
        .await
        .expect("the run settles")
        .expect("task");
    assert!(
        !capture.exists(),
        "the Wine arm removes its capture file once the game is over"
    );
}

// ---------------------------------------------------------------------------------------------
// The member snapshot when the leader exits and its group lives (Pitfall 10, D-31)
// ---------------------------------------------------------------------------------------------

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_record_keeps_the_members_when_the_leader_exits_and_its_child_lives() {
    let home = FakeHome::new("readopt-members-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    let app = "siteapp";
    let _own = begin(&ctx, &home, RunnerName::Sideload, app);
    let pids_file = home.root().join("pids.txt");
    let pids = pids_file.to_string_lossy().into_owned();
    // The leader exits after 400 ms; its child (the Wine loader's game) lives for 3 s.
    let call = site_call(
        RunnerName::Sideload,
        None,
        Some(app),
        &[
            "game",
            "--pids",
            &pids,
            "--child",
            "--child-exit-ms",
            "3000",
            "--exit-after-ms",
            "400",
        ],
    );
    let run = {
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let host = RunnerHost {
                env: BTreeMap::new(),
                path: String::new(),
            };
            call_runner(&ctx, call, &host, Arc::new(NullSink)).await
        })
    };
    let path = record_path(&app_folder(&home), RunnerName::Sideload, app);
    wait_async("the record", || read_record(&path).is_ok()).await;
    // The record starts with no members; the rewrite after the leader's exit names the child.
    let pids_text = loop {
        if let Ok(text) = std::fs::read_to_string(&pids_file) {
            if text.lines().count() == 2 {
                break text;
            }
        }
        tokio::time::sleep(POLL).await;
    };
    let game: Vec<u32> = pids_text
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect();
    strays.add(game[0]);
    strays.add(game[1]);
    let child_stamp = probe::start_time(game[1]).expect("the child's stamp");
    wait_async("the member list to name the child", || {
        read_record(&path).is_ok_and(|r| {
            r.members
                == vec![RecordMember {
                    pid: game[1],
                    stamp: child_stamp,
                }]
        })
    })
    .await;
    let record = read_record(&path).expect("record");
    assert_eq!(record.pid, game[0], "the leader is still the recorded one");
    assert_eq!(record.state, RecordState::Running);
    tokio::time::timeout(LIMIT, run)
        .await
        .expect("the run settles")
        .expect("task");
}

// ---------------------------------------------------------------------------------------------
// 88.3-09, the boot scan: what it adopts, what it refuses, what it owes (D-08, D-31)
// ---------------------------------------------------------------------------------------------

/// The `gamelib.log` lines a context's sink was given, and the per-game log's.
#[derive(Default)]
struct Lines {
    general: Mutex<Vec<String>>,
    /// What the per-game launch logs were given, in order: a raw chunk's text or a line's message.
    game: Mutex<Vec<String>>,
}

impl Lines {
    fn general(&self) -> Vec<String> {
        lock(&self.general).clone()
    }

    fn game(&self) -> Vec<String> {
        lock(&self.game).clone()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl LaunchLogSink for Lines {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }
    fn submit(&self, batches: Vec<TargetBatch>) {
        for batch in batches {
            for entry in batch.entries {
                lock(&self.game).push(match entry {
                    Entry::Raw(text) => text,
                    Entry::Line { msg, .. } => msg,
                });
            }
        }
    }
    fn general(&self, _prefix: Prefix, _level: Level, msg: &str) {
        lock(&self.general).push(msg.to_string());
    }
}

/// What the renderer was pushed.
#[derive(Default)]
struct Pushed(Mutex<Vec<(String, Vec<serde_json::Value>)>>);

impl Pushed {
    /// The `gameStatusUpdate` payloads, in order.
    fn statuses(&self) -> Vec<serde_json::Value> {
        lock(&self.0)
            .iter()
            .filter(|(channel, _)| channel == "gameStatusUpdate")
            .flat_map(|(_, args)| args.clone())
            .collect()
    }
}

impl FrontendEmitter for Pushed {
    fn emit(&self, channel: &str, args: Vec<serde_json::Value>) {
        lock(&self.0).push((channel.to_string(), args));
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis() as u64
}

/// A program that writes `marker` and nothing else, and needs no environment on unix.
fn marker_script(dir: &Path, marker: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join("after.sh");
        std::fs::write(&script, format!("#!/bin/sh\n: > '{}'\n", marker.display()))
            .expect("script");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("mode");
        script
    }
    #[cfg(windows)]
    {
        let script = dir.join("after.bat");
        std::fs::write(
            &script,
            format!("@echo off\r\necho done> \"{}\"\r\n", marker.display()),
        )
        .expect("script");
        script
    }
}

fn script_host() -> RunnerHost {
    let env = if cfg!(windows) {
        ["SystemRoot", "ComSpec", "PATH"]
            .iter()
            .filter_map(|name| std::env::var(name).ok().map(|v| ((*name).to_string(), v)))
            .collect()
    } else {
        BTreeMap::new()
    };
    RunnerHost {
        env,
        path: String::new(),
    }
}

fn after_script(script: &Path, app: &str) -> ScriptRunArgs {
    ScriptRunArgs {
        script_path: script.to_string_lossy().into_owned(),
        stage: ScriptStage::After,
        app_name: app.to_string(),
        executable: None,
        prefix: None,
        runner: "sideload".to_string(),
        title: app.to_string(),
        install_path: None,
        settings_json: "{}".to_string(),
        info_json: "{}".to_string(),
        verbose: false,
        log_target: None,
    }
}

/// A running record for `app` as the funnel writes it.
fn running_record(app: &str, pid: u32, stamp: u64) -> LaunchRecord {
    let now = now_ms();
    LaunchRecord {
        version: RECORD_VERSION,
        runner: "sideload".to_string(),
        app_name: app.to_string(),
        pid,
        stamp,
        pgid: pid,
        members: Vec::new(),
        launch_started_at_ms: now.saturating_sub(5_000),
        start_playing_at_ms: now.saturating_sub(4_000),
        state: RecordState::Running,
        killed_at_ms: None,
        after_script: None,
        capture_offset: None,
        opened_app: None,
    }
}

fn write_record(home: &FakeHome, record: &LaunchRecord) -> PathBuf {
    let path = record_path(&app_folder(home), RunnerName::Sideload, &record.app_name);
    write_atomic(&path, record).expect("the record is written");
    path
}

/// Plants a few bytes in every capture file `app` (under the sideload runner) may have, and answers them.
fn plant_captures(home: &FakeHome, app: &str) -> Vec<PathBuf> {
    let paths = capture_files_of_launch(&app_folder(home), RunnerName::Sideload, app);
    for path in &paths {
        create_capture(path).expect("create the capture file");
        std::fs::write(path, b"game output\n").expect("write the capture file");
    }
    paths
}

/// Creates only the sideload runner arm's capture file of `app` (0600, as `create_capture` makes it) and writes
/// `bytes` to it: what a crashed GameLib's one running game leaves behind.
fn plant_resumable(home: &FakeHome, app: &str, bytes: &[u8]) -> PathBuf {
    let path = capture_file(&app_folder(home), RunnerName::Sideload, app);
    create_capture(&path).expect("create the capture file");
    std::fs::write(&path, bytes).expect("write the capture file");
    path
}

fn append(path: &Path, bytes: &[u8]) {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .expect("open the capture file")
        .write_all(bytes)
        .expect("append");
}

fn game_text(lines: &Lines) -> String {
    lines.game().concat()
}

fn game_lines_with(lines: &Lines, needle: &str) -> usize {
    lines.game().iter().filter(|l| l.contains(needle)).count()
}

/// Ends a test's adopted games the way a closing GameLib does, and waits for the watches.
async fn close_gamelib(ctx: &LaunchCtx) {
    ctx.engine.shutdown.token().cancel();
    wait_async("the watches to end on the shutdown token", || {
        !ctx.registry.games_running()
    })
    .await;
}

/// The stub as a game of its own session that idles until it is ended, with its handle kept by the caller (the
/// record names the game, and the test, not a funnel, is its parent). Its leader and stamp are the proof.
fn spawn_idle_game(home: &FakeHome, strays: &mut Strays) -> (GameHandle, u32, u64) {
    let mut cmd = std::process::Command::new(STUB);
    cmd.arg("idle")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    home.apply(&mut cmd);
    let handle = spawn_game_tracked(cmd, None).expect("spawn the idle game");
    let (pid, stamp) = (handle.pid, handle.stamp.expect("the game's start stamp"));
    strays.add(pid);
    (handle, pid, stamp)
}

/// The pid of a program that has already exited and been reaped.
fn dead_pid() -> u32 {
    let mut child = std::process::Command::new(STUB)
        .arg("exit")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn exit");
    let pid = child.id();
    child.wait().expect("reap");
    pid
}

/// What the timestamp store holds for `app` under `key`.
fn stored(home: &FakeHome, app: &str, key: &str) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(
        home.root()
            .join("userdata")
            .join("store")
            .join("timestamp.json"),
    )
    .ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value.pointer(&format!("/{app}/{key}")).cloned()
}

fn lines_with(lines: &Lines, needle: &str) -> usize {
    lines
        .general()
        .iter()
        .filter(|line| line.contains(needle))
        .count()
}

/// T-88.3-20: a record whose pid is alive with another start stamp is some other process now. It is removed and
/// nothing is signalled, the named process included.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_record_whose_pid_is_alive_with_another_stamp_is_removed_and_nothing_is_signalled() {
    let home = FakeHome::new("readopt-wrongstamp-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let path = write_record(&home, &running_record("stubapp", pid, stamp + 1));

    let report = start(&ctx);
    assert_eq!(
        (
            report.adopted,
            report.removed,
            report.owed_scripts,
            report.skipped
        ),
        (0, 1, 0, 0)
    );
    assert!(!path.exists(), "the record of another process is removed");
    assert!(!ctx.registry.games_running());
    // Not signalled: the process the record named is still running, with its own stamp.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(probe::is_alive(pid), "the named process was signalled");
    assert_eq!(probe::start_time(pid), Some(stamp));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_record_whose_game_is_gone_is_removed_without_playtime() {
    let home = FakeHome::new("readopt-gone-");
    let ctx = ctx_over(&home);
    let path = write_record(&home, &running_record("stubapp", dead_pid(), 12345));
    let captures = plant_captures(&home, "stubapp");
    // Another game's capture is not this game's to remove.
    let other = capture_file(&app_folder(&home), RunnerName::Sideload, "otherapp");
    create_capture(&other).expect("create the other capture");

    let report = start(&ctx);
    assert_eq!((report.adopted, report.removed), (0, 1));
    assert!(!path.exists());
    assert_eq!(
        captures.len(),
        2,
        "a sideload has a runner and a wine capture"
    );
    for capture in &captures {
        assert!(!capture.exists(), "a game that is gone keeps no capture");
    }
    assert!(other.exists(), "another game's capture is untouched");
    assert!(!ctx.registry.games_running());
    assert_eq!(stored(&home, "stubapp", "lastPlayed"), None);
    assert_eq!(stored(&home, "stubapp", "totalPlayed"), None);
}

/// D-31: a launch the quit ended owes its after script to the next start. It runs there, bounded and held by a
/// registrant, records no second play time, and the record goes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_quit_killed_record_runs_its_after_script_at_boot_then_is_removed() {
    let home = FakeHome::new("readopt-owed-");
    let ctx = ctx_over(&home);
    let marker = home.root().join("owed-ran.txt");
    let script = marker_script(home.root(), &marker);
    let mut record = running_record("stubapp", dead_pid(), 12345);
    record.state = RecordState::QuitKilled;
    record.killed_at_ms = Some(now_ms());
    record.after_script = Some(after_script(&script, "stubapp"));
    let path = write_record(&home, &record);
    let captures = plant_captures(&home, "stubapp");

    let report = start_with_host(&ctx, &script_host());
    assert_eq!(
        (report.adopted, report.owed_scripts, report.skipped),
        (0, 1, 0)
    );
    for capture in &captures {
        assert!(!capture.exists(), "the quit's kill ended the game");
    }
    wait_async("the owed after script to run", || marker.exists()).await;
    wait_async("the record to be removed after the script", || {
        !path.exists()
    })
    .await;
    assert_eq!(
        stored(&home, "stubapp", "lastPlayed"),
        None,
        "a second play time was recorded"
    );
    assert!(!ctx.registry.games_running());
    // Its registrants are gone with it: nothing is left for the exit to wait for.
    assert_eq!(
        ctx.engine.shutdown.drain(Duration::from_secs(2)),
        Vec::<&'static str>::new()
    );
}

/// An owed after script that is gone by the next start is lost with its record, so the user is told.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_owed_after_script_that_cannot_start_tells_the_user() {
    let home = FakeHome::new("readopt-owed-missing-");
    let dialogs = Arc::new(ScriptedDialogs::default());
    let mut ctx = ctx_over(&home);
    ctx.dialogs = Some(dialogs.clone());
    let script = home.root().join("gone.sh");
    let mut record = running_record("stubapp", dead_pid(), 12345);
    record.state = RecordState::QuitKilled;
    record.killed_at_ms = Some(now_ms());
    record.after_script = Some(after_script(&script, "stubapp"));
    let path = write_record(&home, &record);

    start_with_host(&ctx, &script_host());
    wait_async("the dialog", || !dialogs.asked().is_empty()).await;
    wait_async("the record to be removed", || !path.exists()).await;
    let asked = dialogs.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].message.contains("gone.sh"), "{asked:?}");
}

/// 88.3 WR-01: a record written while the leader lived carries no members. When the leader later exits and
/// its child lives on, the re-adopted game is still running (the live path's definition of over is the leader
/// gone and the group empty); only the group's end finishes the session.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_re_adopted_game_whose_leader_exits_is_over_only_when_its_group_is() {
    let home = FakeHome::new("readopt-leader-exit-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    let pids_file = home.root().join("pids.txt");
    let mut cmd = std::process::Command::new(STUB);
    cmd.args([
        "game",
        "--pids",
        &pids_file.to_string_lossy(),
        "--child",
        "--child-exit-ms",
        "4000",
        "--exit-after-ms",
        "1500",
    ])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    home.apply(&mut cmd);
    let mut handle = spawn_game_tracked(cmd, None).expect("spawn the game");
    let (pid, stamp) = (handle.pid, handle.stamp.expect("the game's start stamp"));
    strays.add(pid);
    // The record as the funnel writes it while the leader lives: no members.
    let path = write_record(&home, &running_record("stubapp", pid, stamp));

    let report = start_with_host(&ctx, &script_host());
    assert_eq!(report.adopted, 1, "{report:?}");
    // The leader exits (and is reaped, so it no longer reads as alive); its child lives on.
    handle
        .reap_status()
        .expect("the leader exits and is reaped");
    assert!(!probe::is_alive(pid), "the leader is gone");
    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert!(probe::group_alive(pid), "the child still lives");
    assert!(
        ctx.registry.games_running(),
        "a game whose leader exited but whose group lives is still running"
    );
    assert!(path.exists(), "its record stays while the group lives");
    wait_async("the session to finish after the group ends", || {
        !ctx.registry.games_running() && !path.exists()
    })
    .await;
}

/// 88.3 WR-02: a Play on the game while the owed script runs writes its own `running` record to the same path.
/// The owed task's cleanup must not remove it.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_owed_script_leaves_a_newer_launchs_record_alone() {
    use std::os::unix::fs::PermissionsExt;
    let home = FakeHome::new("readopt-owed-new-");
    let ctx = ctx_over(&home);
    let marker = home.root().join("owed-ran.txt");
    let mut record = running_record("stubapp", dead_pid(), 12345);
    record.state = RecordState::QuitKilled;
    record.killed_at_ms = Some(now_ms());
    // The newer launch's record, staged beside the home, then copied over the owed one by the script itself.
    let newer = running_record("stubapp", std::process::id(), 777);
    let staged = home.root().join("staged-record.json");
    write_atomic(&staged, &newer).expect("staged");
    let script = home.root().join("after.sh");
    record.after_script = Some(after_script(&script, "stubapp"));
    let path = write_record(&home, &record);
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\ncp '{}' '{}'\n: > '{}'\n",
            staged.display(),
            path.display(),
            marker.display()
        ),
    )
    .expect("script");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("mode");

    let report = start_with_host(&ctx, &script_host());
    assert_eq!(report.owed_scripts, 1);
    wait_async("the owed after script to run", || marker.exists()).await;
    // The task's cleanup runs after the script returns: wait for its registrant to go, then look.
    assert_eq!(
        ctx.engine.shutdown.drain(Duration::from_secs(5)),
        Vec::<&'static str>::new()
    );
    let kept = read_record(&path).expect("the newer launch's record stays");
    assert_eq!(kept.state, RecordState::Running);
    assert_eq!(kept.pid, newer.pid);
}

/// T-88.3-21: a boot reads at most 64 records and stops at its deadline; the rest stay on disk with one line.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_boot_scan_stops_at_its_record_cap_and_its_deadline() {
    let home = FakeHome::new("readopt-cap-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let gone = dead_pid();
    for n in 0..100 {
        write_record(&home, &running_record(&format!("app-{n:03}"), gone, 12345));
    }
    let launches = app_folder(&home).join("launches");
    let json_files = || {
        std::fs::read_dir(&launches)
            .expect("launches")
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".json"))
            .count()
    };
    assert_eq!(json_files(), 100);

    // The cap: 64 read (each a gone game, so removed), 36 left, one line.
    let report = start(&ctx);
    assert_eq!(READOPT_RECORD_CAP, 64);
    assert_eq!((report.removed, report.skipped), (64, 36), "{report:?}");
    assert_eq!(json_files(), 36);
    assert_eq!(
        lines_with(&lines, "left 36 launch records for the next start"),
        1
    );

    // The deadline: a boot that has no time left reads none and leaves them all, with one more line.
    let report = start_bounded(&ctx, &RunnerHost::default(), 64, Duration::ZERO);
    assert_eq!((report.removed, report.skipped), (0, 36), "{report:?}");
    assert_eq!(json_files(), 36);
    assert_eq!(
        lines_with(&lines, "left 36 launch records for the next start"),
        2
    );
}

/// A file the scan cannot read as a record is removed only when it is a regular file of the current user's; a
/// link or a folder named like a record is left alone and nothing behind the link is touched.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_invalid_record_is_removed_only_when_it_is_a_regular_file_of_ours() {
    let home = FakeHome::new("readopt-invalid-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let launches = app_folder(&home).join("launches");
    std::fs::create_dir_all(&launches).expect("launches");

    // Ours and regular: garbage, a record filed under another name, and (unix) a readable-by-others record.
    let garbage = plant(&launches, "sideload-garbage.json", b"{ not json");
    let misfiled = launches.join("sideload-misfiled.json");
    write_atomic(&misfiled, &running_record("elsewhere", dead_pid(), 1)).expect("misfiled");
    #[cfg(unix)]
    let loose = {
        use std::os::unix::fs::PermissionsExt;
        let path = launches.join("sideload-loose.json");
        write_atomic(&path, &running_record("loose", dead_pid(), 1)).expect("loose");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("mode");
        path
    };

    // Not removed: a symlink (its target is untouched) and a directory.
    let victim = home.root().join("victim.txt");
    std::fs::write(&victim, b"keep").expect("victim");
    #[cfg(unix)]
    let link = {
        let path = launches.join("sideload-link.json");
        std::os::unix::fs::symlink(&victim, &path).expect("symlink");
        path
    };
    let folder = launches.join("sideload-folder.json");
    std::fs::create_dir(&folder).expect("folder");

    let report = start(&ctx);
    let removed_files = if cfg!(unix) { 3 } else { 2 };
    let left = if cfg!(unix) { 2 } else { 1 };
    assert_eq!(
        (report.adopted, report.removed, report.skipped),
        (0, removed_files, left),
        "{report:?}"
    );
    assert!(!garbage.exists(), "garbage of ours is removed");
    assert!(
        !misfiled.exists(),
        "a record under the wrong name is removed"
    );
    #[cfg(unix)]
    {
        assert!(
            !loose.exists(),
            "a record of ours readable by others is removed"
        );
        assert!(link.symlink_metadata().is_ok(), "the link was removed");
    }
    assert_eq!(std::fs::read(&victim).expect("victim"), b"keep");
    assert!(folder.is_dir(), "the folder was removed");
    assert_eq!(lines_with(&lines, "refused and left in place"), left);
}

/// A game adopted at boot is in the registry: a manager's Stop (`kill_tracked`) ends it through its proof, its
/// session finishes like a live one's (play time, the after script, the record removed).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_of_an_adopted_game_ends_it_through_its_proof() {
    let home = FakeHome::new("readopt-stop-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    let marker = home.root().join("stop-ran.txt");
    let script = marker_script(home.root(), &marker);
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let mut record = running_record("stubapp", pid, stamp);
    record.after_script = Some(after_script(&script, "stubapp"));
    let path = write_record(&home, &record);
    let captures = plant_captures(&home, "stubapp");

    let report = start_with_host(&ctx, &script_host());
    assert_eq!(report.adopted, 1, "{report:?}");
    assert!(ctx.registry.games_running(), "the quit dialog would ask");
    assert!(probe::is_alive(pid));
    for capture in &captures {
        assert!(
            capture.exists(),
            "a running re-adopted game keeps its capture"
        );
    }

    let stopped = ctx
        .registry
        .kill_tracked(&ctx.engine.shutdown, Some("sideload"), Some("stubapp"))
        .await;
    assert_eq!(stopped, 1);
    wait_async("the game to end", || !probe::is_alive(pid)).await;
    wait_async("the session to finish", || {
        !ctx.registry.games_running() && !path.exists() && ctx.sessions.is_empty()
    })
    .await;
    for capture in &captures {
        assert!(
            !capture.exists(),
            "the proved-over game's capture is removed"
        );
    }
    // A Stop is not the quit: play time and the after script, as at the end of a live launch.
    assert!(stored(&home, "stubapp", "lastPlayed").is_some());
    wait_async("the after script", || marker.exists()).await;
}

/// 88.3 WR-03: a re-adopted game leads its single-flight key while it runs, so a second Play of it joins instead
/// of starting a second copy; the key is free again once the game has ended.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_re_adopted_game_holds_its_flight_until_it_ends() {
    use gamelib_launch::funnel::flights::Enter;
    let home = FakeHome::new("readopt-flight-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    write_record(&home, &running_record("stubapp", pid, stamp));

    let report = start_with_host(&ctx, &script_host());
    assert_eq!(report.adopted, 1, "{report:?}");
    let join = match ctx.flights.enter("sideload", "stubapp") {
        Enter::Join(join) => join,
        Enter::Lead(_) => panic!("a second Play of a re-adopted game must join, not lead"),
    };

    let stopped = ctx
        .registry
        .kill_tracked(&ctx.engine.shutdown, Some("sideload"), Some("stubapp"))
        .await;
    assert_eq!(stopped, 1);
    let value = join
        .wait(&ctx.engine.shutdown)
        .await
        .expect("the joiner hears the game end");
    assert_eq!(value, serde_json::json!({ "status": "done" }));
    wait_async("the session to finish", || {
        !ctx.registry.games_running() && ctx.sessions.is_empty()
    })
    .await;
    assert!(
        matches!(ctx.flights.enter("sideload", "stubapp"), Enter::Lead(_)),
        "the key is free once the game has ended"
    );
}

/// 88.3 WR-12: a Play already in flight when the boot scan finds a record for the same game owns the game, so the
/// scan adopts nothing: no second session, no registry entry, the record stays for the next start and the process
/// is left alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_play_already_in_flight_keeps_the_boot_scan_from_adopting_its_game() {
    use gamelib_launch::funnel::flights::Enter;
    let home = FakeHome::new("readopt-flight-first-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let path = write_record(&home, &running_record("stubapp", pid, stamp));

    // The Play leads the key first, as a launch that began before the scan reached the record.
    let Enter::Lead(play) = ctx.flights.enter("sideload", "stubapp") else {
        panic!("the key is free at the start");
    };

    let report = start_with_host(&ctx, &script_host());
    assert_eq!(report.adopted, 0, "{report:?}");
    assert_eq!(report.skipped, 1, "{report:?}");
    assert!(!ctx.registry.games_running(), "nothing is registered");
    assert!(
        ctx.sessions.for_run("sideload", "stubapp").is_none(),
        "no session began over the Play's game"
    );
    assert!(path.exists(), "the record stays for the next start");
    assert!(probe::is_alive(pid), "the process is left alone");

    // The key is still the Play's: it settles it as it would.
    let Enter::Join(join) = ctx.flights.enter("sideload", "stubapp") else {
        panic!("the Play still holds the key");
    };
    play.settle(serde_json::json!({ "status": "done" }));
    let value = join
        .wait(&ctx.engine.shutdown)
        .await
        .expect("the joiner hears the Play");
    assert_eq!(value, serde_json::json!({ "status": "done" }));
}

/// A watch ended by the shutdown token leaves the game running and its record on disk, so its capture file
/// stays too: a resumed tail would read from it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_adopted_game_keeps_its_capture_when_gamelib_closes_first() {
    let home = FakeHome::new("readopt-keep-capture-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let path = write_record(&home, &running_record("stubapp", pid, stamp));
    let captures = plant_captures(&home, "stubapp");

    let report = start(&ctx);
    assert_eq!(report.adopted, 1, "{report:?}");
    ctx.engine.shutdown.token().cancel();
    wait_async("the watch to end on the shutdown token", || {
        !ctx.registry.games_running()
    })
    .await;
    assert!(
        probe::is_alive(pid),
        "the shutdown must leave the game running"
    );
    assert!(path.exists(), "the record stays for the next start");
    for capture in &captures {
        assert!(capture.exists(), "the capture stays while the game runs");
    }
}

/// D-31 for a re-adopted game: the quit's kill (`kill_all`) records play time at the kill, marks the record
/// `quitKilled` and leaves the after script owed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_quit_kill_of_an_adopted_game_records_playtime_at_the_kill() {
    let home = FakeHome::new("readopt-quit-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let mut strays = Strays(Vec::new());
    let marker = home.root().join("quit-ran.txt");
    let script = marker_script(home.root(), &marker);
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let mut record = running_record("stubapp", pid, stamp);
    record.after_script = Some(after_script(&script, "stubapp"));
    let path = write_record(&home, &record);

    assert_eq!(start_with_host(&ctx, &script_host()).adopted, 1);
    let t0 = now_ms();
    let killed = ctx.registry.kill_all(&ctx.engine.shutdown).await;
    let t1 = now_ms();
    assert_eq!(killed, 1);
    wait_async("the game to end", || !probe::is_alive(pid)).await;
    wait_async("the watch to finish", || {
        !ctx.registry.games_running() && ctx.sessions.is_empty()
    })
    .await;

    let kept = read_record(&path).expect("the record is kept for the next start");
    assert_eq!(kept.state, RecordState::QuitKilled);
    let killed_at = kept.killed_at_ms.expect("the kill time");
    assert!(
        (t0..=t1).contains(&killed_at),
        "{killed_at} not in {t0}..={t1}"
    );
    assert!(kept.after_script.is_some(), "the script is still owed");
    assert_eq!(
        stored(&home, "stubapp", "lastPlayed"),
        Some(serde_json::json!(iso_string(killed_at))),
        "play time is recorded at the kill"
    );
    assert!(stored(&home, "stubapp", "totalPlayed").is_some());
    assert!(!marker.exists(), "the after script ran at the quit");
    assert_eq!(
        lines_with(
            &lines,
            "stubapp was ended by the quit; its after script is owed to the next start"
        ),
        1,
        "{:?}",
        lines.general()
    );
}

/// A launch with no after script owes nothing at the quit's kill: its record is removed at the kill, as the funnel's
/// end would, its play time is recorded once there, and its line makes no owed claim (quick 261128-dth).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_quit_kill_of_an_adopted_game_with_no_after_script_removes_its_record() {
    let home = FakeHome::new("readopt-quit-noscript-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let path = write_record(&home, &running_record("stubapp", pid, stamp));

    assert_eq!(start(&ctx).adopted, 1);
    let t0 = now_ms();
    let killed = ctx.registry.kill_all(&ctx.engine.shutdown).await;
    let t1 = now_ms();
    assert_eq!(killed, 1);
    wait_async("the game to end", || !probe::is_alive(pid)).await;
    wait_async("the watch to finish", || {
        !ctx.registry.games_running() && ctx.sessions.is_empty()
    })
    .await;

    assert!(
        !path.exists(),
        "a quit-kill that owes no after script removes the record at the kill"
    );
    let last_played =
        stored(&home, "stubapp", "lastPlayed").expect("play time is recorded at the kill");
    let last_played = last_played.as_str().expect("an ISO string").to_string();
    assert!(
        iso_string(t0) <= last_played && last_played <= iso_string(t1),
        "{last_played} not between the two instants around the kill"
    );
    let total_played = stored(&home, "stubapp", "totalPlayed").expect("total play time");
    assert_eq!(
        lines
            .general()
            .iter()
            .filter(|line| line.as_str() == "stubapp was ended by the quit")
            .count(),
        1,
        "{:?}",
        lines.general()
    );
    assert_eq!(lines_with(&lines, "after script is owed"), 0);

    let again = start(&ctx);
    assert_eq!(
        (
            again.adopted,
            again.removed,
            again.owed_scripts,
            again.skipped
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(
        stored(&home, "stubapp", "lastPlayed"),
        Some(serde_json::json!(last_played))
    );
    assert_eq!(stored(&home, "stubapp", "totalPlayed"), Some(total_played));
}

/// Pitfall 9: nothing is announced until the renderer listens; `announce` then says Playing for every adopted
/// game and marks the context, and a game adopted after that is announced as it is adopted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn announce_sends_playing_for_every_adopted_game_and_later_adoptions_at_once() {
    let home = FakeHome::new("readopt-announce-");
    let pushed = Arc::new(Pushed::default());
    let ctx = ctx_with(&home, Some(pushed.clone()));
    let mut strays = Strays(Vec::new());
    let (_a, pid_a, stamp_a) = spawn_idle_game(&home, &mut strays);
    let (_b, pid_b, stamp_b) = spawn_idle_game(&home, &mut strays);
    write_record(&home, &running_record("first", pid_a, stamp_a));

    assert_eq!(start(&ctx).adopted, 1);
    assert!(
        pushed.statuses().is_empty(),
        "announced before the renderer listens: {:?}",
        pushed.statuses()
    );
    assert_eq!(announce(&ctx), 1);
    assert_eq!(
        pushed.statuses(),
        vec![serde_json::json!({ "appName": "first", "runner": "sideload", "status": "playing" })]
    );

    // A second start after the mark (a game adopted later) is announced at once, with no second `announce`.
    write_record(&home, &running_record("second", pid_b, stamp_b));
    assert_eq!(start(&ctx).adopted, 1);
    assert_eq!(
        pushed.statuses().last(),
        Some(
            &serde_json::json!({ "appName": "second", "runner": "sideload", "status": "playing" })
        )
    );
    assert_eq!(
        announce(&ctx),
        2,
        "both are announced again on the next frontendReady"
    );

    // Ended by the quit's kill, both leave the registry.
    assert_eq!(ctx.registry.kill_all(&ctx.engine.shutdown).await, 2);
    wait_async("both watches to finish", || !ctx.registry.games_running()).await;
}

/// A reloaded page has lost its statuses: `announce` says Playing for each launch whose game still runs, under the
/// launch's own runner, and never for a run no launch owns or one that has ended.
#[tokio::test]
async fn announce_sends_playing_for_each_launch_whose_game_runs() {
    let home = FakeHome::new("readopt-announce-live-");
    let pushed = Arc::new(Pushed::default());
    let ctx = ctx_with(&home, Some(pushed.clone()));
    let mut strays = Strays(Vec::new());
    let mut register = |runner: &str, key: &str| {
        let (handle, _, _) = spawn_idle_game(&home, &mut strays);
        let ids = RunIds {
            runner: runner.to_string(),
            key: key.to_string(),
            abort_id: key.to_string(),
            stream_id: String::new(),
        };
        ctx.registry
            .register_game(ids, 0, Default::default(), handle)
    };
    // A sideloaded Wine game runs under the runner `wine`; a bridged game's wine run belongs to no launch.
    let game = register("wine", "alpha");
    register("wine", "steambridge-10");
    let session = begin(&ctx, &home, RunnerName::Sideload, "alpha");
    // Before its game has started a launch is not announced.
    assert_eq!(announce(&ctx), 0);
    ctx.sessions.attach_entry(session.id(), game);

    assert_eq!(announce(&ctx), 1);
    assert_eq!(
        pushed.statuses(),
        vec![serde_json::json!({ "appName": "alpha", "runner": "sideload", "status": "playing" })]
    );
    ctx.registry.unregister(game);
    assert_eq!(announce(&ctx), 0, "the game ended");
}

// ---------------------------------------------------------------------------------------------
// quick 261128-vqs: a re-adopted game's log resumes from its capture file
// ---------------------------------------------------------------------------------------------

/// THE TRACER: the record says the crashed GameLib had handed 7 bytes of the capture to the game's log. The
/// re-adopted game's later output reaches that log under the resumed line, and the tail drains before the removal.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_re_adopted_game_resumes_its_capture_from_the_recorded_offset() {
    let home = FakeHome::new("readopt-resume-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let mut record = running_record("stubapp", pid, stamp);
    record.capture_offset = Some(7);
    let path = write_record(&home, &record);
    let capture = plant_resumable(&home, "stubapp", b"before\n");

    let report = start(&ctx);
    assert_eq!(report.adopted, 1, "{report:?}");
    assert_eq!(game_lines_with(&lines, RE_ADOPTED_RESUMED_LINE), 1);
    assert_eq!(game_lines_with(&lines, RE_ADOPTED_LINE), 0);
    assert_eq!(lines_with(&lines, "not resumed"), 0);

    append(&capture, b"after one\n");
    wait_async("the appended output to reach the game's log", || {
        game_text(&lines).contains("after one\n")
    })
    .await;

    // Output written right before the game's end is drained before the capture goes.
    append(&capture, b"last words\n");
    let stopped = ctx
        .registry
        .kill_tracked(&ctx.engine.shutdown, Some("sideload"), Some("stubapp"))
        .await;
    assert_eq!(stopped, 1);
    wait_async("the session to finish and the capture to go", || {
        !capture.exists() && !path.exists() && ctx.sessions.is_empty()
    })
    .await;
    let text = game_text(&lines);
    assert!(text.contains("last words\n"), "{text:?}");
    assert!(
        !text.contains("before\n"),
        "what was logged before the restart is not repeated: {text:?}"
    );
    assert_eq!(
        lines.game().last().map(String::as_str),
        Some(END_OF_LOG),
        "the end marker comes after the drained output"
    );
    assert!(text.find("last words").expect("words") < text.find(END_OF_LOG).expect("end"));
}

/// T-261128-vqs-01 and -03: a capture path swapped for a symlink is not read, whatever it points at.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_swapped_capture_is_not_resumed() {
    let home = FakeHome::new("readopt-swapped-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let mut record = running_record("stubapp", pid, stamp);
    record.capture_offset = Some(0);
    write_record(&home, &record);
    let victim = home.root().join("victim.txt");
    std::fs::write(&victim, b"secret\n").expect("victim");
    let capture = capture_file(&app_folder(&home), RunnerName::Sideload, "stubapp");
    std::fs::create_dir_all(capture.parent().expect("parent")).expect("launches");
    std::os::unix::fs::symlink(&victim, &capture).expect("symlink");

    assert_eq!(start(&ctx).adopted, 1);
    assert_eq!(game_lines_with(&lines, RE_ADOPTED_LINE), 1);
    assert_eq!(game_lines_with(&lines, RE_ADOPTED_RESUMED_LINE), 0);
    assert!(!game_text(&lines).contains("secret"));
    assert_eq!(lines_with(&lines, "not resumed (not-regular)"), 1);
    let victim_path = victim.to_string_lossy().into_owned();
    let capture_path = capture.to_string_lossy().into_owned();
    let pid_text = pid.to_string();
    for line in lines.general() {
        for secret in [
            &victim_path,
            &capture_path,
            &pid_text,
            &"secret".to_string(),
        ] {
            assert!(
                !line.contains(secret.as_str()),
                "{line:?} carries {secret:?}"
            );
        }
    }
    close_gamelib(&ctx).await;
    assert_eq!(std::fs::read(&victim).expect("victim"), b"secret\n");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_capture_readable_by_others_is_not_resumed() {
    use std::os::unix::fs::PermissionsExt;
    let home = FakeHome::new("readopt-loose-capture-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let mut record = running_record("stubapp", pid, stamp);
    record.capture_offset = Some(0);
    write_record(&home, &record);
    let capture = plant_resumable(&home, "stubapp", b"zzloose\n");
    std::fs::set_permissions(&capture, std::fs::Permissions::from_mode(0o644)).expect("mode");

    assert_eq!(start(&ctx).adopted, 1);
    assert_eq!(lines_with(&lines, "not resumed (insecure)"), 1);
    assert_eq!(game_lines_with(&lines, RE_ADOPTED_LINE), 1);
    assert!(!game_text(&lines).contains("zzloose"));
    close_gamelib(&ctx).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_capture_shorter_than_its_offset_is_not_resumed() {
    let home = FakeHome::new("readopt-short-capture-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let mut record = running_record("stubapp", pid, stamp);
    record.capture_offset = Some(10);
    write_record(&home, &record);
    plant_resumable(&home, "stubapp", b"abc");

    assert_eq!(start(&ctx).adopted, 1);
    assert_eq!(lines_with(&lines, "not resumed (short)"), 1);
    assert_eq!(game_lines_with(&lines, RE_ADOPTED_LINE), 1);
    assert_eq!(game_lines_with(&lines, RE_ADOPTED_RESUMED_LINE), 0);
    close_gamelib(&ctx).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_captures_of_one_sideload_launch_are_not_resumed() {
    let home = FakeHome::new("readopt-ambiguous-capture-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let mut record = running_record("stubapp", pid, stamp);
    record.capture_offset = Some(0);
    write_record(&home, &record);
    plant_captures(&home, "stubapp");

    assert_eq!(start(&ctx).adopted, 1);
    assert_eq!(lines_with(&lines, "not resumed (ambiguous)"), 1);
    assert_eq!(game_lines_with(&lines, RE_ADOPTED_LINE), 1);
    assert!(!game_text(&lines).contains("game output"));
    close_gamelib(&ctx).await;
}

/// A record with no offset (the player's log was off, or the record is version 1) gets the D-09 line and no
/// refusal line: there was nothing to resume.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_record_with_no_offset_gets_the_fallback_line_and_no_refusal() {
    let home = FakeHome::new("readopt-no-offset-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    write_record(&home, &running_record("stubapp", pid, stamp));
    let capture = plant_resumable(&home, "stubapp", b"zzold\n");

    assert_eq!(start(&ctx).adopted, 1);
    assert_eq!(game_lines_with(&lines, RE_ADOPTED_LINE), 1);
    assert_eq!(game_lines_with(&lines, RE_ADOPTED_RESUMED_LINE), 0);
    assert_eq!(lines_with(&lines, "not resumed"), 0);
    append(&capture, b"zzmore\n");
    tokio::time::sleep(Duration::from_millis(400)).await;
    let text = game_text(&lines);
    assert!(
        !text.contains("zzold") && !text.contains("zzmore"),
        "nothing is tailed"
    );
    close_gamelib(&ctx).await;
}

/// Task 3: a resumed tail keeps the record's offset current as the live run's did (the first advance at once).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_record_follows_a_resumed_tail() {
    let home = FakeHome::new("readopt-resumed-tail-record-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let mut record = running_record("stubapp", pid, stamp);
    record.capture_offset = Some(7);
    let path = write_record(&home, &record);
    let capture = plant_resumable(&home, "stubapp", b"before\n");

    assert_eq!(start(&ctx).adopted, 1);
    append(&capture, b"more\n");
    wait_async("the appended output to reach the game's log", || {
        game_text(&lines).contains("more\n")
    })
    .await;
    wait_async("the record to carry the tail's offset", || {
        read_record(&path).is_ok_and(|r| r.capture_offset == Some(12))
    })
    .await;
    close_gamelib(&ctx).await;
}

/// T-261128-vqs-06: GameLib closing first stops the resumed tail at once with no drain and leaves the offset it
/// reached in the record, with the record and the capture file in place, for the next start.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_resumed_tail_stopped_by_the_shutdown_leaves_its_offset_in_the_record() {
    let home = FakeHome::new("readopt-resumed-tail-shutdown-");
    let lines = Arc::new(Lines::default());
    let ctx = ctx_over(&home).with_log_sink(lines.clone());
    let mut strays = Strays(Vec::new());
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let mut record = running_record("stubapp", pid, stamp);
    record.capture_offset = Some(7);
    let path = write_record(&home, &record);
    let capture = plant_resumable(&home, "stubapp", b"before\n");

    assert_eq!(start(&ctx).adopted, 1);
    // The first advance is written at once; the second is only noted until the period is up or the tail stops.
    append(&capture, b"more\n");
    wait_async("the first output to reach the game's log", || {
        game_text(&lines).contains("more\n")
    })
    .await;
    append(&capture, b"again\n");
    wait_async("the second output to reach the game's log", || {
        game_text(&lines).contains("again\n")
    })
    .await;

    close_gamelib(&ctx).await;
    assert!(probe::is_alive(pid), "the shutdown leaves the game running");
    let kept = read_record(&path).expect("the record stays for the next start");
    assert_eq!(kept.state, RecordState::Running);
    assert_eq!(kept.capture_offset, Some(18));
    assert!(capture.exists(), "the capture stays while the game runs");
}

// ---------------------------------------------------------------------------------------------
// Apps macOS started (quick 261224-eqy): the record names the app, so a Stop after a restart ends it
// ---------------------------------------------------------------------------------------------

#[test]
fn a_record_keeps_its_opened_app_and_has_no_key_without_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = record_path(dir.path(), RunnerName::Sideload, "alpha");
    let mut record = sample();
    let without = serde_json::to_value(&record).expect("value");
    assert!(without.get("openedApp").is_none(), "{without}");
    write_atomic(&path, &record).expect("writes");
    assert_eq!(read_record(&path).expect("reads").opened_app, None);

    record.opened_app = Some(PathBuf::from("/System/Applications/Chess.app"));
    write_atomic(&path, &record).expect("writes");
    assert_eq!(
        read_record(&path).expect("reads").opened_app,
        record.opened_app
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_record_of_a_run_names_its_opened_app() {
    let home = FakeHome::new("readopt-opened_app-record-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    let app = "siteapp";
    let _own = begin(&ctx, &home, RunnerName::Sideload, app);
    // Nothing runs from the bundle: only what the record says is looked at.
    let bundle = home.root().join("Fake.app");
    let pids_file = home.root().join("pids.txt");
    let pids = pids_file.to_string_lossy().into_owned();
    let call = site_call(
        RunnerName::Sideload,
        None,
        Some(app),
        &["game", "--pids", &pids, "--exit-after-ms", "1200"],
    );
    let run = {
        let (ctx, bundle) = (ctx.clone(), bundle.clone());
        tokio::spawn(async move {
            let host = RunnerHost {
                env: BTreeMap::new(),
                path: String::new(),
            };
            call_runner_opening_app(&ctx, call, &host, Arc::new(NullSink), bundle).await
        })
    };
    let path = record_path(&app_folder(&home), RunnerName::Sideload, app);
    wait_async("the record", || read_record(&path).is_ok()).await;
    strays.add(first_pid(&pids_file).await);
    assert_eq!(read_record(&path).expect("record").opened_app, Some(bundle));
    tokio::time::timeout(LIMIT, run)
        .await
        .expect("the run settles")
        .expect("task");
}

/// GameLib closed or crashed while the app ran: `open` outlived it, the next start adopts `open` from the record,
/// and a Stop ends the app with it, sparing the copy that was open before the run.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_of_an_adopted_run_ends_its_opened_app() {
    use std::os::unix::process::CommandExt;
    let home = FakeHome::new("readopt-opened_app-stop-");
    let ctx = ctx_over(&home);
    let mut strays = Strays(Vec::new());
    // A fake bundle whose program is a copy of the stub, never of an Apple binary: macOS kills a copy of one.
    let bundle = home.root().join("Fake.app");
    let folder = bundle.join("Contents").join("MacOS");
    std::fs::create_dir_all(&folder).expect("the fake bundle");
    let program = folder.join("Fake");
    std::fs::copy(STUB, &program).expect("copy the stub into the bundle");
    // In a group of its own and no descendant of the run, as an app macOS starts is.
    let start_app = |strays: &mut Strays| {
        let mut cmd = std::process::Command::new(&program);
        cmd.arg("idle")
            .process_group(0)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        home.apply(&mut cmd);
        let child = cmd.spawn().expect("spawn the fake app");
        strays.add(child.id());
        child
    };

    let mut already_open = start_app(&mut strays);
    wait_async("the first copy to run from the bundle", || {
        probe::pids_running_inside(&bundle).contains(&already_open.id())
    })
    .await;
    // The stand-in for `open`.
    let (_handle, pid, stamp) = spawn_idle_game(&home, &mut strays);
    let mut opened = start_app(&mut strays);
    wait_async("the run's copy to run from the bundle", || {
        probe::pids_running_inside(&bundle).contains(&opened.id())
    })
    .await;
    let mut record = running_record("stubapp", pid, stamp);
    record.opened_app = Some(bundle.clone());
    write_record(&home, &record);

    let report = start_with_host(&ctx, &script_host());
    assert_eq!(report.adopted, 1, "{report:?}");
    let stopped = ctx
        .registry
        .kill_tracked(&ctx.engine.shutdown, Some("sideload"), Some("stubapp"))
        .await;
    assert_eq!(stopped, 1);
    let opened_alive = probe::is_alive(opened.id());
    assert!(!opened_alive, "the app of the adopted run was left running");
    wait_async("the leader to end", || !probe::is_alive(pid)).await;
    assert!(
        probe::is_alive(already_open.id()),
        "a copy of the app that was open before the run was ended"
    );
    wait_async("the session to finish", || !ctx.registry.games_running()).await;
    let _ = opened.wait();
    let _ = already_open.kill();
    let _ = already_open.wait();
}

/// Quick 261231-fqv: the record a Steam game's watch keeps lies beside the launch records, and neither boot scan of the
/// other two kinds reads or removes it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_followed_record_survives_the_boot_scan_beside_the_other_records() {
    let home = FakeHome::new("readopt-followed-");
    let ctx = ctx_over(&home);
    let app_folder = ctx.engine.paths.app_folder.clone();
    let followed = FollowedGame {
        version: FOLLOWED_VERSION,
        app_id: "281990".to_string(),
        pids: vec![RecordMember { pid: 7, stamp: 9 }],
    };
    write_followed(&app_folder, &followed).expect("write the record");
    let path = followed_path(&app_folder, "281990");

    let report = start(&ctx);
    assert_eq!(
        (
            report.adopted,
            report.removed,
            report.owed_scripts,
            report.skipped
        ),
        (0, 0, 0, 0)
    );
    assert!(path.exists(), "the boot scan left the record");
    assert!(owed_scripts(&app_folder).is_empty());
    assert!(path.exists(), "the owed scan left the record");

    let launch = write_record(&home, &running_record("stubapp", dead_pid(), 1));
    let owed = OwedScript {
        version: OWED_VERSION,
        app_id: "400".to_string(),
        prefix: None,
        game: None,
    };
    write_owed(&app_folder, &owed).expect("write the owed script");
    assert_eq!(followed_games(&app_folder), [followed]);
    assert!(launch.exists() && owed_path(&app_folder, "400").exists());
}
