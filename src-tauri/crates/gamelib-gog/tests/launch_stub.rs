//! The GOG launch over the real stub process (92-24, D-13, D-17): `launch::launch` for a native mac game runs gogdl as a Game
//! (`SpawnClass::Game`: the user's own process, which outlives GameLib's helpers) and answers launched.
//!
//! The tracer builds a [`LaunchRequest`] directly (the hook that wraps it is 92-26's) and awaits `launch::launch` over the
//! production steps. gogdl is the stub binary: the transcript it replays is picked through the game's own settings env
//! (`enviromentOptions`, which the production `setupEnvVars` hands the run), so the case reaches the child the way a user's
//! environment variable would. A recording runner sits over the production seam and keeps what each call was handed.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::RecordingEmitter;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::launch::{self, GamelibLaunchSteps, LaunchHosts, LaunchRequest};
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::runner::{CallRunnerSeam, GogRunner, SeamFuture};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::golden_dir;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_launch::runner::stream::{LaunchLogSink, LogHandOff, OutputSink};
use gamelib_log::frame::FrameTarget;
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const APP: &str = "1000000001";
const TITLE: &str = "Oracle Quest";

/// Keeps every line the launch logs to `gamelib.log`.
#[derive(Default)]
struct Lines(Mutex<Vec<String>>);

impl LaunchLogSink for Lines {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, _batches: Vec<TargetBatch>) {}

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.0
            .lock()
            .unwrap()
            .push(format!("{} {}: {msg}", prefix.as_str(), level.as_str()));
    }
}

/// The production seam, keeping what each call was handed.
struct Recording {
    inner: CallRunnerSeam,
    calls: Mutex<Vec<RunnerCallArgs>>,
}

impl GogRunner for Recording {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        self.calls.lock().unwrap().push(args.clone());
        self.inner.run(args, host, sink)
    }
}

struct World {
    home: FakeHome,
    ctx: GogCtx,
    runner: Arc<Recording>,
    lines: Arc<Lines>,
    record: PathBuf,
}

fn world(platform_dir: &str) -> World {
    let home = FakeHome::new("gog-launch-");
    let root = home.root().to_path_buf();
    // The user's alternative binary: what `getGOGdlBin` reads first.
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altGogdlBin": common::STUB } }).to_string(),
    )
    .unwrap();
    let record = root.join("record.json");
    // The game's own settings: the stub's case and record file ride the settings env. The case is the synthetic clean exit
    // the golden recorded (D-05): the real capture's own exit is the sandbox failure of the machine it was taken on.
    let case = common::scripted_case(&root, "launch-exits-cleanly", "", "", 0);
    std::fs::create_dir_all(root.join("GamesConfig")).unwrap();
    std::fs::write(
        root.join("GamesConfig").join(format!("{APP}.json")),
        json!({
            "version": "v0",
            APP: {
                "enviromentOptions": [
                    { "key": "GAMELIB_GOG_STUB_CASE", "value": case.to_string_lossy() },
                    { "key": "GAMELIB_GOG_STUB_RECORD", "value": record.to_string_lossy() },
                ],
            },
        })
        .to_string(),
    )
    .unwrap();
    let _ = platform_dir;
    let emitter = Arc::new(RecordingEmitter::new());
    let lines = Arc::new(Lines::default());
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            EnginePlatform::Mac,
            EnginePaths {
                app_folder: root.clone(),
                user_data: root.clone(),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        )
        .with_online(true)
        .with_emitter(emitter),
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
        InfoPlatform::Mac,
        InfoPaths {
            app_folder: root.clone(),
            user_data: root.clone(),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.11.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    let launch_ctx =
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(lines.clone()));
    let runner = Arc::new(Recording {
        inner: CallRunnerSeam::new(launch_ctx.clone()),
        calls: Mutex::new(Vec::new()),
    });
    let ctx = GogCtx::new(
        launch_ctx,
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Mac,
    )
    .with_runner(runner.clone());
    World {
        home,
        ctx,
        runner,
        lines,
        record,
    }
}

impl World {
    fn install_path(&self) -> PathBuf {
        self.home.root().join("home/Games").join(TITLE)
    }

    /// An `osx` game in the library and in the installed list, its folder on disk.
    fn seed_native_game(&self) {
        std::fs::create_dir_all(self.install_path()).unwrap();
        let record = json!({
            "platform": "osx",
            "executable": "",
            "install_path": self.install_path().to_string_lossy(),
            "install_size": "1 GB",
            "is_dlc": false,
            "version": "1.0",
            "appName": APP,
            "installedDLCs": [],
            "language": "en-US",
            "buildId": "1000",
            "installedWithDLCs": false,
        });
        let entry = json!({
            "runner": "gog",
            "app_name": APP,
            "title": TITLE,
            "art_cover": "",
            "art_square": "",
            "folder_name": TITLE,
            "install": {},
            "is_installed": false,
            "canRunOffline": false,
        });
        cache(&self.ctx, GogCache::Library)
            .unwrap()
            .set("games", Json::from(json!([entry])))
            .unwrap();
        store(&self.ctx, GogStore::Installed)
            .unwrap()
            .set("installed", Json::from(json!([record])))
            .unwrap();
        refresh_installed(&self.ctx);
    }

    fn request(&self) -> LaunchRequest {
        let mut env: std::collections::BTreeMap<String, String> = self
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
        LaunchRequest {
            app_name: APP.to_string(),
            launch_arguments: None,
            args: Vec::new(),
            no_gui: false,
            log: LogHandOff {
                target: FrameTarget {
                    kind: "game".to_string(),
                    app_name: Some(APP.to_string()),
                    runner: Some("gog".to_string()),
                    log_type: Some("launch".to_string()),
                },
                disabled: false,
                rotate: true,
            },
            host: RunnerHost {
                env,
                path: String::new(),
            },
        }
    }

    fn steps(&self) -> GamelibLaunchSteps {
        GamelibLaunchSteps::new(
            self.ctx.clone(),
            LaunchHosts {
                runner: self.request().host,
                ..LaunchHosts::default()
            },
        )
    }

    fn logged(&self) -> String {
        self.lines.0.lock().unwrap().join("\n")
    }
}

/// The argv of the `launch--darwin--native` golden, with its two paths made real.
fn golden_argv(world: &World) -> Vec<String> {
    let path = golden_dir("launch").join("launch--darwin--native.json");
    let case: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    case["runnerCalls"][0]["commandParts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| {
            part.as_str()
                .unwrap()
                .replace(
                    "<HOME>/Library/Application Support/GameLib/gog_store/auth.json",
                    &world.ctx.paths.auth_json.to_string_lossy(),
                )
                .replace(
                    "<HOME>/Games/Oracle Quest",
                    &world.install_path().to_string_lossy(),
                )
        })
        .collect()
}

/// The tracer: a native mac game launched through `launch::launch` runs the stub as a Game and answers launched.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tracer_a_native_mac_launch_runs_gogdl_as_a_game_and_answers_launched() {
    let world = world("darwin");
    world.seed_native_game();
    let outcome = launch::launch(&world.ctx, &world.steps(), world.request()).await;

    let calls = world.runner.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1, "one gogdl call: {}", world.logged());
    let class = match calls[0].spawn_class {
        SpawnClassArg::Game => "game",
        SpawnClassArg::Helper => "helper",
    };
    println!(
        "tracer gog launch launched={} class={class}",
        outcome.launched
    );
    assert!(outcome.launched, "{}", world.logged());
    assert_eq!(class, "game");
    assert_eq!(calls[0].command_parts, golden_argv(&world));
    assert_eq!(calls[0].abort_id.as_deref(), Some(APP));
    assert_eq!(
        calls[0].log_message_prefix.as_deref(),
        Some("Launching Oracle Quest")
    );

    // The stub saw the same argv, and the case reached it through the game's settings env.
    let recorded: Value =
        serde_json::from_str(&std::fs::read_to_string(&world.record).unwrap()).unwrap();
    let argv: Vec<String> = recorded["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_string())
        .collect();
    assert_eq!(argv, golden_argv(&world));
    assert!(outcome.rotated, "the launch log took the rotation");
}

/// A launch whose options do not split is refused before gogdl runs: the answer is `false` and nothing was spawned.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_launch_whose_options_do_not_split_runs_nothing() {
    let world = world("darwin");
    world.seed_native_game();
    let mut request = world.request();
    request.launch_arguments = Some(
        serde_json::from_value(json!({ "type": "basic", "parameters": "--fast 'unterminated" }))
            .unwrap(),
    );
    let outcome = launch::launch(&world.ctx, &world.steps(), request).await;
    assert!(!outcome.launched);
    assert!(world.runner.calls.lock().unwrap().is_empty(), "nothing ran");
}
