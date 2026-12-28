//! What the stub tests share: a legendary context over a fake profile whose `altLegendaryBin` is the stub, the fake
//! Epic status page, the files the stub writes and a few process helpers. Included by `runner_stub.rs` and
//! `shutdown_stub.rs` (each integration test file is its own crate, so a helper one of them leaves unused is fine).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::fetch::{
    DownloadOutcome, Fetch, FetchError, FetchFuture, FetchRequest, FetchResponse, Progress,
};
use gamelib_engine::testing::{RecordingEmitter, RecordingUi};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::testing::fixtures_root;
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

/// `text` with every path that follows one of `placeholders` spelled with `/` only. A golden writes
/// `<TOOLS>/redist/legendary/x.exe`; on Windows the engine joins with `\`, so the replay's `real -> placeholder`
/// swap leaves `<TOOLS>\redist\legendary/x.exe`. A mixed-separator path names the same file on Windows, so the
/// separators after a placeholder are made one before the comparison. Text outside such a path keeps its backslashes
/// (`HKEY_CLASSES_ROOT\com.epicgames.launcher`).
pub fn slash_after_placeholders(text: &str, placeholders: &[&str]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((at, placeholder)) = placeholders
        .iter()
        .filter_map(|p| rest.find(p).map(|at| (at, *p)))
        .min_by_key(|(at, _)| *at)
    {
        let tail_from = at + placeholder.len();
        out.push_str(&rest[..tail_from]);
        let tail = &rest[tail_from..];
        let end = tail
            .find(|c: char| c == '"' || c == '\'' || c.is_whitespace())
            .unwrap_or(tail.len());
        // A path inside JSON text carries its backslashes doubled; both spellings end as one slash.
        out.push_str(&tail[..end].replace("\\\\", "/").replace('\\', "/"));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

pub const STUB: &str = env!("CARGO_BIN_EXE_gamelib-legendary-stub");
/// The title of the committed real `info --json` transcripts.
pub const APP: &str = "a65a0afe57db4cd1ae1d3f38e5c536a2";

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

/// The Epic status page, up.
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

/// A legendary context over a fake profile whose `altLegendaryBin` is the stub, and what the stub is told.
pub struct Rig {
    pub home: FakeHome,
    /// Holds the stub's record and spawn files.
    pub tmp: tempfile::TempDir,
    pub ctx: LegendaryCtx,
}

pub fn launch_ctx(root: &Path, shutdown: Shutdown) -> Arc<LaunchCtx> {
    launch_ctx_with(root, shutdown, |engine| engine)
}

/// [`launch_ctx`] with the engine context adjusted before it is shared (a recording emitter and UI, say).
pub fn launch_ctx_with(
    root: &Path,
    shutdown: Shutdown,
    wire: impl FnOnce(EngineCtx) -> EngineCtx,
) -> Arc<LaunchCtx> {
    launch_ctx_over(root, shutdown, wire, None)
}

/// [`launch_ctx_with`] whose launch log sink is `log` when one is given.
fn launch_ctx_over(
    root: &Path,
    shutdown: Shutdown,
    wire: impl FnOnce(EngineCtx) -> EngineCtx,
    log: Option<Arc<RecordingLog>>,
) -> Arc<LaunchCtx> {
    let engine = Arc::new(wire(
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
            shutdown,
        )
        .with_fetch(Arc::new(StatusPageUp))
        .with_online(true),
    ));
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
        "0.0.0".to_string(),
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
        Rig::with_shutdown(Shutdown::new())
    }

    pub fn with_shutdown(shutdown: Shutdown) -> Rig {
        Rig::build(shutdown, |engine| engine, None)
    }

    /// A rig whose launch log lines and batches are kept.
    pub fn logged() -> (Rig, Arc<RecordingLog>) {
        let log = Arc::new(RecordingLog::default());
        let rig = Rig::build(Shutdown::new(), |engine| engine, Some(log.clone()));
        (rig, log)
    }

    /// A rig whose engine pushes to a recording renderer emitter and a recording UI (the sidecar's frames).
    pub fn wired(shutdown: Shutdown) -> (Rig, Arc<RecordingEmitter>, Arc<RecordingUi>) {
        let emitter = Arc::new(RecordingEmitter::new());
        let ui = Arc::new(RecordingUi::new());
        let (e, u) = (emitter.clone(), ui.clone());
        let rig = Rig::build(
            shutdown,
            move |engine| engine.with_emitter(e).with_ui(u),
            None,
        );
        (rig, emitter, ui)
    }

    fn build(
        shutdown: Shutdown,
        wire: impl FnOnce(EngineCtx) -> EngineCtx,
        log: Option<Arc<RecordingLog>>,
    ) -> Rig {
        let home = FakeHome::new("legendary-runner-stub-");
        let root = home.root().to_path_buf();
        // The user's alternative binary: what `getLegendaryBin` reads first.
        std::fs::write(
            root.join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": STUB } }).to_string(),
        )
        .unwrap();
        let ctx = LegendaryCtx::new(
            launch_ctx_over(&root, shutdown, wire, log),
            LegendaryPaths::derive(&root, &root.join("tools"), None),
            Platform::Linux,
            false,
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
            "GAMELIB_LEGENDARY_STUB_CASE".to_string(),
            case.to_string_lossy().into_owned(),
        );
        env.insert(
            "GAMELIB_LEGENDARY_STUB_RECORD".to_string(),
            self.record().to_string_lossy().into_owned(),
        );
        env.insert(
            "GAMELIB_LEGENDARY_STUB_SPAWNS".to_string(),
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
}

/// A committed real transcript's case directory.
pub fn transcript(case: &str) -> PathBuf {
    fixtures_root().join("transcripts").join(case)
}

/// The JSON a `--json` transcript printed on stdout.
pub fn stdout_json(case: &str) -> Value {
    let chunks: Value = serde_json::from_str(
        &std::fs::read_to_string(transcript(case).join("chunks.json")).unwrap(),
    )
    .unwrap();
    let stdout: String = chunks
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["pipe"] == "stdout")
        .map(|c| c["text"].as_str().unwrap())
        .collect();
    serde_json::from_str(&stdout).unwrap()
}

impl Rig {
    /// Makes the account signed in (`user.json` exists), which `refresh` and the update check need.
    pub fn sign_in(&self) {
        std::fs::create_dir_all(&self.ctx.paths.config_dir).unwrap();
        std::fs::write(&self.ctx.paths.user_json, "{}").unwrap();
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

/// A case directory the stub replays and then holds until it is killed: the real `list --third-party` chunks, so
/// the run has begun (and written its output) before anything ends it.
pub fn held_list_case(dir: &Path) -> PathBuf {
    let case = dir.join("held-list");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::copy(
        transcript("list-third-party").join("chunks.json"),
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

/// Whether process `pid` exists (a zombie counts: the tests wait for the run to end first, which reaps it).
pub fn pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }
    #[cfg(not(unix))]
    {
        std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}")])
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(&pid.to_string()))
    }
}

/// The outer limit on a test: far above the bounds it passes.
pub const OUTER: Duration = Duration::from_secs(30);

pub async fn within<T>(what: &str, future: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(OUTER, future)
        .await
        .unwrap_or_else(|_| panic!("{what} did not answer within {OUTER:?}"))
}

/// A case the stub replays with no output and a clean exit.
pub fn quiet_case(dir: &Path) -> PathBuf {
    let case = dir.join("quiet");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::write(case.join("chunks.json"), "[]").unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

/// A case the stub replays with no output at all and then holds until it is killed: a wedged child.
pub fn silent_case(dir: &Path) -> PathBuf {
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

/// Runs the stub once outside the crate so the first exec of a freshly built binary (the OS scans it) is not counted against a
/// test's idle bound. It names no spawn file, so it is not counted.
pub fn warm_up_the_stub(dir: &Path) {
    let case = quiet_case(&dir.join("warm-up"));
    let status = std::process::Command::new(STUB)
        .env_clear()
        .env("GAMELIB_LEGENDARY_STUB_CASE", &case)
        .status()
        .expect("the stub did not start");
    assert!(status.success());
}
