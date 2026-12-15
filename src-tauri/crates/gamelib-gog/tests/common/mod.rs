//! What the stub tests share: a GOG context over a fake profile whose `altGogdlBin` is the stub, the fake Epic status
//! page the launch context wants, the files the stub writes, a recording log sink and a few process helpers. Included
//! by `runner_stub.rs`, `shutdown_stub.rs` and `idle_bound.rs` (each integration test file is its own crate, so a
//! helper one of them leaves unused is fine).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::{Clock, SystemClock};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::fetch::{
    DownloadOutcome, Fetch, FetchError, FetchFuture, FetchRequest, FetchResponse, Progress,
};
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::testing::fixtures_root;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

pub const STUB: &str = env!("CARGO_BIN_EXE_gamelib-gog-stub");

/// What the stub wrote when it failed to start (see `fail` in the stub), empty when it never did.
#[allow(dead_code)]
pub fn stub_failures() -> String {
    std::fs::read_to_string(format!("{STUB}.failure.txt")).unwrap_or_default()
}

/// Every gamelib.log line and every per-target batch a run writes, as text a test can search.
#[derive(Default)]
pub struct RecordingLog {
    lines: Mutex<Vec<String>>,
}

impl RecordingLog {
    /// Everything recorded so far, one entry per line or batch.
    pub fn all(&self) -> Vec<String> {
        self.lines.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl LaunchLogSink for RecordingLog {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, batches: Vec<TargetBatch>) {
        self.lines
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("{batches:?}"));
    }

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.lines
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(format!("{} [{}] {msg}", level.as_str(), prefix.as_str()));
    }
}

/// The Epic status page, up (the launch context's fetch seam wants one; gogdl never asks).
pub struct StatusPageUp;

impl Fetch for StatusPageUp {
    fn get(&self, _req: FetchRequest) -> FetchFuture<'_, Result<FetchResponse, FetchError>> {
        Box::pin(async {
            Ok(FetchResponse {
                status: 200,
                headers: Vec::new(),
                body: br#"{"components":[{"name":"Epic Games Store","status":"operational"}]}"#
                    .to_vec(),
            })
        })
    }

    fn download<'a>(
        &'a self,
        _req: FetchRequest,
        _dest: &'a Path,
        _progress: &'a (dyn Fn(Progress) + Send + Sync),
        _cancel: CancellationToken,
    ) -> FetchFuture<'a, Result<DownloadOutcome, FetchError>> {
        Box::pin(async { Err(FetchError::Io) })
    }
}

/// A GOG context over a fake profile whose `altGogdlBin` is the stub, and what the stub is told.
pub struct Rig {
    pub home: FakeHome,
    /// Holds the stub's record and spawn files.
    pub tmp: tempfile::TempDir,
    pub ctx: GogCtx,
}

pub fn launch_ctx(
    root: &Path,
    shutdown: Shutdown,
    log: Option<Arc<dyn LaunchLogSink>>,
) -> Arc<LaunchCtx> {
    launch_ctx_at(root, root, shutdown, log, None)
}

/// [`launch_ctx`] with the app folder and the user-data folder apart and a bundled-binaries root (`public_dir`).
pub fn launch_ctx_at(
    app_folder: &Path,
    user_data: &Path,
    shutdown: Shutdown,
    log: Option<Arc<dyn LaunchLogSink>>,
    public_dir: Option<PathBuf>,
) -> Arc<LaunchCtx> {
    launch_ctx_timed(
        app_folder,
        user_data,
        shutdown,
        log,
        public_dir,
        Arc::new(SystemClock),
    )
}

/// [`launch_ctx_at`] over a given clock (a `FixedClock` the expiry tests move by hand).
pub fn launch_ctx_timed(
    app_folder: &Path,
    user_data: &Path,
    shutdown: Shutdown,
    log: Option<Arc<dyn LaunchLogSink>>,
    public_dir: Option<PathBuf>,
    clock: Arc<dyn Clock>,
) -> Arc<LaunchCtx> {
    let root = app_folder;
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            clock,
            EnginePlatform::Linux,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: user_data.to_path_buf(),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            shutdown,
        )
        .with_fetch(Arc::new(StatusPageUp))
        .with_online(true),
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
            user_data: user_data.to_path_buf(),
            temp: root.join("temp"),
            public_dir,
        },
        "0.11.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    let launch = LaunchCtx::new(engine, knownfix, wine, info);
    Arc::new(match log {
        Some(sink) => launch.with_log_sink(sink),
        None => launch,
    })
}

impl Rig {
    pub fn new() -> Rig {
        Rig::build(Shutdown::new(), None, true)
    }

    pub fn with_shutdown(shutdown: Shutdown) -> Rig {
        Rig::build(shutdown, None, true)
    }

    /// A rig with no `altGogdlBin` and no bundled binary: gogdl cannot be resolved.
    pub fn without_binary() -> Rig {
        Rig::build(Shutdown::new(), None, false)
    }

    /// A rig whose launch context logs to a recording sink.
    pub fn logged() -> (Rig, Arc<RecordingLog>) {
        let log = Arc::new(RecordingLog::default());
        (Rig::build(Shutdown::new(), Some(log.clone()), true), log)
    }

    fn build(shutdown: Shutdown, log: Option<Arc<RecordingLog>>, alt_bin: bool) -> Rig {
        let home = FakeHome::new("gog-runner-stub-");
        let root = home.root().to_path_buf();
        // The user's alternative binary: what `getGOGdlBin` reads first.
        if alt_bin {
            std::fs::write(
                root.join("config.json"),
                json!({ "version": "v0", "defaultSettings": { "altGogdlBin": STUB } }).to_string(),
            )
            .unwrap();
        }
        let sink = log.map(|l| l as Arc<dyn LaunchLogSink>);
        let ctx = GogCtx::new(
            launch_ctx(&root, shutdown, sink),
            GogPaths::derive(&root, &root, &root.join("tools")),
            Platform::Linux,
        );
        Rig {
            home,
            tmp: tempfile::tempdir().unwrap(),
            ctx,
        }
    }

    pub fn record(&self) -> PathBuf {
        self.tmp.path().join("record.json")
    }

    pub fn spawns(&self) -> PathBuf {
        self.tmp.path().join("spawns.txt")
    }

    /// The runner host: what a child inherits (the fake profile, what a child needs to start at all) and the
    /// stub's three variables.
    pub fn host(&self, case: &Path) -> Value {
        let mut env: BTreeMap<String, String> = self
            .home
            .env()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
            .collect();
        for key in ["PATH", "SystemRoot"] {
            if let Ok(value) = std::env::var(key) {
                env.insert(key.to_string(), value);
            }
        }
        env.insert(
            "GAMELIB_GOG_STUB_CASE".to_string(),
            case.to_string_lossy().into_owned(),
        );
        env.insert(
            "GAMELIB_GOG_STUB_RECORD".to_string(),
            self.record().to_string_lossy().into_owned(),
        );
        env.insert(
            "GAMELIB_GOG_STUB_SPAWNS".to_string(),
            self.spawns().to_string_lossy().into_owned(),
        );
        json!({ "env": env, "path": "" })
    }

    /// The stub's record of its last run.
    pub fn recorded(&self) -> Value {
        let text = std::fs::read_to_string(self.record()).expect("the stub wrote no record");
        serde_json::from_str(&text).unwrap()
    }

    /// How many times the stub was spawned: one line (its pid) per spawn.
    pub fn spawn_count(&self) -> usize {
        std::fs::read_to_string(self.spawns()).map_or(0, |t| t.lines().count())
    }

    /// The pids of every stub spawned so far, in order.
    pub fn spawned_pids(&self) -> Vec<u32> {
        std::fs::read_to_string(self.spawns())
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.trim().parse().ok())
            .collect()
    }
}

/// A committed transcript's case directory.
pub fn transcript(case: &str) -> PathBuf {
    fixtures_root().join("transcripts").join(case)
}

/// A case directory the stub replays and then holds until it is killed: the real `--version` chunks, so the run has
/// begun (and written its output) before anything ends it.
pub fn held_version_case(dir: &Path) -> PathBuf {
    let case = dir.join("held-version");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::copy(
        transcript("version").join("chunks.json"),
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

/// A case directory that prints `stdout` and `stderr` as given and exits with `code`.
pub fn scripted_case(dir: &Path, name: &str, stdout: &str, stderr: &str, code: i64) -> PathBuf {
    let case = dir.join(name);
    std::fs::create_dir_all(&case).unwrap();
    let mut chunks = Vec::new();
    if !stdout.is_empty() {
        chunks.push(json!({ "pipe": "stdout", "text": stdout, "delayMs": 0 }));
    }
    if !stderr.is_empty() {
        chunks.push(json!({ "pipe": "stderr", "text": stderr, "delayMs": 0 }));
    }
    std::fs::write(case.join("chunks.json"), Value::Array(chunks).to_string()).unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "exit": { "code": code, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

/// Whether process `pid` exists and has not exited. Answered through `gamelib_proc::probe::is_alive`, which counts a
/// zombie as gone on every host (`kill -0` counted a killed child its parent had not reaped as alive).
pub fn pid_alive(pid: u32) -> bool {
    gamelib_proc::probe::is_alive(pid)
}

/// Ends process `pid` outright: `kill -KILL` on unix, `taskkill /F /PID` on Windows. Errors are ignored (the process
/// may already be gone).
pub fn kill_pid(pid: u32) {
    let status = if cfg!(windows) {
        std::process::Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
    } else {
        std::process::Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
    };
    drop(status);
}

/// The platforms and the build word a process proof runs under: Windows on a Windows host, else Mac (the recorded
/// native path). For a non-Windows context `call_runner` spawns `./<bin>` with the runner folder as `current_dir`,
/// and CreateProcessW resolves a relative program against the parent's working directory (the D-47 note at
/// `program_to_spawn`), so a Mac context cannot start the stub on a Windows host; production always builds the
/// context from the host.
pub fn host_contexts() -> (EnginePlatform, InfoPlatform, Platform, &'static str) {
    if cfg!(windows) {
        (
            EnginePlatform::Windows,
            InfoPlatform::Windows,
            Platform::Windows,
            "windows",
        )
    } else {
        (EnginePlatform::Mac, InfoPlatform::Mac, Platform::Mac, "osx")
    }
}
