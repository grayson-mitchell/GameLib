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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::fetch::{
    DownloadOutcome, Fetch, FetchError, FetchFuture, FetchRequest, FetchResponse, Progress,
};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::dispatch;
use gamelib_legendary::stores;
use gamelib_legendary::testing::fixtures_root;
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

const STUB: &str = env!("CARGO_BIN_EXE_gamelib-legendary-stub");
/// The title of the committed real `info --json` transcripts.
const APP: &str = "a65a0afe57db4cd1ae1d3f38e5c536a2";

/// The Epic status page, up.
struct StatusPageUp;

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
struct Rig {
    home: FakeHome,
    /// Holds the stub's record and spawn files.
    tmp: tempfile::TempDir,
    ctx: LegendaryCtx,
}

fn launch_ctx(root: &Path, shutdown: Shutdown) -> Arc<LaunchCtx> {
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
            user_data: root.to_path_buf(),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info))
}

impl Rig {
    fn new() -> Rig {
        Rig::with_shutdown(Shutdown::new())
    }

    fn with_shutdown(shutdown: Shutdown) -> Rig {
        let home = FakeHome::new("legendary-runner-stub-");
        let root = home.root().to_path_buf();
        // The user's alternative binary: what `getLegendaryBin` reads first.
        std::fs::write(
            root.join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": STUB } }).to_string(),
        )
        .unwrap();
        let ctx = LegendaryCtx::new(
            launch_ctx(&root, shutdown),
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

    fn record(&self) -> PathBuf {
        self.tmp.path().join("record.json")
    }

    fn spawns(&self) -> PathBuf {
        self.tmp.path().join("spawns.txt")
    }

    /// The runner host: what a child inherits (the fake profile, what a child needs to start at all) and the
    /// stub's three variables.
    fn host(&self, case: &Path) -> Value {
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
    fn recorded(&self) -> Value {
        let text = std::fs::read_to_string(self.record()).expect("the stub wrote no record");
        serde_json::from_str(&text).unwrap()
    }

    /// How many times the stub was spawned: one line (its pid) per spawn.
    fn spawn_count(&self) -> usize {
        std::fs::read_to_string(self.spawns()).map_or(0, |t| t.lines().count())
    }
}

/// A committed real transcript's case directory.
fn transcript(case: &str) -> PathBuf {
    fixtures_root().join("transcripts").join(case)
}

/// The JSON a `--json` transcript printed on stdout.
fn stdout_json(case: &str) -> Value {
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
