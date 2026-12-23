//! What the stub tests share: a nile context over a fake profile whose `altNileBin` is the stub, the fake Epic status
//! page the launch context wants, the files the stub writes, a recording log sink and a few process helpers. Included
//! by `runner_stub.rs` and `shutdown_stub.rs` (each integration test file is its own crate, so a
//! helper one of them leaves unused is fine).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::fetch::{
    DownloadOutcome, Fetch, FetchError, FetchFuture, FetchRequest, FetchResponse, Progress,
};
use gamelib_engine::sinks::EngineUi;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::{Http, HttpError, HttpFuture, Request};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

/// An `Http` that fails every request: nothing a test does may leave the process.
struct NoHttp;

impl Http for NoHttp {
    fn send(&self, _request: Request) -> HttpFuture<'_> {
        Box::pin(async { Err(HttpError::Network("no network in a test".to_string())) })
    }
}

pub const STUB: &str = env!("CARGO_BIN_EXE_gamelib-nile-stub");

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

/// The Epic status page, up (the launch context's fetch seam wants one; nile never asks).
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

/// A nile context over a fake profile whose `altNileBin` is the stub, and what the stub is told.
pub struct Rig {
    pub home: FakeHome,
    /// Holds the stub's record and spawn files.
    pub tmp: tempfile::TempDir,
    pub ctx: NileCtx,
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
    launch_ctx_ui(app_folder, user_data, shutdown, log, public_dir, None)
}

/// [`launch_ctx_at`] with a UI whose `send_shell_frame` sees the frames an op sends (`nileSignInChanged`).
pub fn launch_ctx_ui(
    app_folder: &Path,
    user_data: &Path,
    shutdown: Shutdown,
    log: Option<Arc<dyn LaunchLogSink>>,
    public_dir: Option<PathBuf>,
    ui: Option<Arc<dyn EngineUi>>,
) -> Arc<LaunchCtx> {
    launch_ctx_on(
        app_folder,
        user_data,
        shutdown,
        log,
        public_dir,
        ui,
        EnginePlatform::Linux,
    )
}

/// [`launch_ctx_ui`] with the engine (and information) context on `platform`.
pub fn launch_ctx_on(
    app_folder: &Path,
    user_data: &Path,
    shutdown: Shutdown,
    log: Option<Arc<dyn LaunchLogSink>>,
    public_dir: Option<PathBuf>,
    ui: Option<Arc<dyn EngineUi>>,
    platform: EnginePlatform,
) -> Arc<LaunchCtx> {
    let root = app_folder;
    let info_platform = match platform {
        EnginePlatform::Windows => InfoPlatform::Windows,
        EnginePlatform::Mac => InfoPlatform::Mac,
        EnginePlatform::Linux => InfoPlatform::Linux,
    };
    let engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        platform,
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
    .with_online(true);
    let engine = Arc::new(match ui {
        Some(ui) => engine.with_ui(ui),
        None => engine,
    });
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
        info_platform,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: user_data.to_path_buf(),
            temp: root.join("temp"),
            public_dir,
        },
        "0.11.0".to_string(),
        Shutdown::new(),
        Arc::new(NoHttp),
    ));
    let launch = LaunchCtx::new(engine, knownfix, wine, info);
    Arc::new(match log {
        Some(sink) => launch.with_log_sink(sink),
        None => launch,
    })
}

impl Rig {
    pub fn new() -> Rig {
        Rig::build(Shutdown::new(), None, true, None)
    }

    /// A rig whose engine is on Windows when the host is (Linux otherwise, as [`Rig::new`]). The runner spawns by the target
    /// platform's rules: a Linux engine runs `./<bin>` in the binary's folder, which Windows resolves against the test's own
    /// working directory rather than the child's, so a test that runs a Game-class child on a Windows host needs the
    /// engine on the host's platform, as production has it.
    pub fn on_host_platform() -> Rig {
        let platform = if cfg!(windows) {
            EnginePlatform::Windows
        } else {
            EnginePlatform::Linux
        };
        Rig::build_on(Shutdown::new(), None, true, None, platform)
    }

    pub fn with_shutdown(shutdown: Shutdown) -> Rig {
        Rig::build(shutdown, None, true, None)
    }

    /// A rig with no `altNileBin` and no bundled binary: nile cannot be resolved.
    pub fn without_binary() -> Rig {
        Rig::build(Shutdown::new(), None, false, None)
    }

    /// A rig whose launch context logs to a recording sink.
    pub fn logged() -> (Rig, Arc<RecordingLog>) {
        let log = Arc::new(RecordingLog::default());
        (
            Rig::build(Shutdown::new(), Some(log.clone()), true, None),
            log,
        )
    }

    /// A rig whose launch context logs to a recording sink and whose UI is `ui` (the frames an op sends).
    pub fn observed(ui: Arc<dyn EngineUi>) -> (Rig, Arc<RecordingLog>) {
        let log = Arc::new(RecordingLog::default());
        (
            Rig::build(Shutdown::new(), Some(log.clone()), true, Some(ui)),
            log,
        )
    }

    /// [`Rig::observed`] with no `altNileBin` and no bundled binary: nile cannot be resolved.
    pub fn observed_without_binary(ui: Arc<dyn EngineUi>) -> (Rig, Arc<RecordingLog>) {
        let log = Arc::new(RecordingLog::default());
        (
            Rig::build(Shutdown::new(), Some(log.clone()), false, Some(ui)),
            log,
        )
    }

    fn build(
        shutdown: Shutdown,
        log: Option<Arc<RecordingLog>>,
        alt_bin: bool,
        ui: Option<Arc<dyn EngineUi>>,
    ) -> Rig {
        Rig::build_on(shutdown, log, alt_bin, ui, EnginePlatform::Linux)
    }

    fn build_on(
        shutdown: Shutdown,
        log: Option<Arc<RecordingLog>>,
        alt_bin: bool,
        ui: Option<Arc<dyn EngineUi>>,
        platform: EnginePlatform,
    ) -> Rig {
        let home = FakeHome::new("nile-runner-stub-");
        let root = home.root().to_path_buf();
        // The user's alternative binary: what `getNileBin` reads first.
        if alt_bin {
            std::fs::write(
                root.join("config.json"),
                json!({ "version": "v0", "defaultSettings": { "altNileBin": STUB } }).to_string(),
            )
            .unwrap();
        }
        let sink = log.map(|l| l as Arc<dyn LaunchLogSink>);
        let ctx = NileCtx::new(
            launch_ctx_on(&root, &root, shutdown, sink, None, ui, platform),
            NilePaths::derive(&root, &root, &root.join("tools")),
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
    pub fn host(&self, script: &Path) -> Value {
        self.host_with(script, &[])
    }

    /// [`Rig::host`] with more variables for the stub (`NILE_STUB_HANG`).
    pub fn host_with(&self, script: &Path, extra: &[(&str, &str)]) -> Value {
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
            "NILE_STUB_SCRIPT".to_string(),
            script.to_string_lossy().into_owned(),
        );
        env.insert(
            "NILE_STUB_RECORD".to_string(),
            self.record().to_string_lossy().into_owned(),
        );
        env.insert(
            "NILE_STUB_SPAWNS".to_string(),
            self.spawns().to_string_lossy().into_owned(),
        );
        for (name, value) in extra {
            env.insert((*name).to_string(), (*value).to_string());
        }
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

/// A script file the stub replays: `body` is the script's JSON (see the stub's header).
pub fn script_file(dir: &Path, name: &str, body: Value) -> PathBuf {
    let path = dir.join(format!("{name}.json"));
    std::fs::write(&path, body.to_string()).unwrap();
    path
}

/// A script that prints `stdout` and `stderr` as given and exits with `code`.
pub fn scripted(dir: &Path, name: &str, stdout: &str, stderr: &str, code: i64) -> PathBuf {
    script_file(
        dir,
        name,
        json!({ "stdout": stdout, "stderr": stderr, "code": code }),
    )
}

/// Whether process `pid` exists and has not exited. Answered through `gamelib_proc::probe::is_alive`, which counts a
/// zombie as gone on every host (`kill -0` counted a killed child its parent had not reaped as alive).
pub fn pid_alive(pid: u32) -> bool {
    gamelib_proc::probe::is_alive(pid)
}
