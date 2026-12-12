//! At GameLib's exit a launch in flight settles inside the drain bound, comet is gone and the game is not (92-26, T-92-136, D-17).
//!
//! `SpecProcRunner` (what the runner spawns through) watches `gamelib_core::shutdown::global()`, and a cancelled token cannot be
//! reset, so this is the only test of this binary (the same reason as `shutdown_repair_stub.rs`). The test holds a real
//! `GogHooks::launch` in flight over the stub: the stub is the game (a `SpawnClass::Game` process, held until killed) and comet
//! (a `SpawnClass::Helper`, held too), told apart by the env they are started with. It then does what `run_exit` does: the funnel
//! races the whole launch against the shutdown token (`launch-funnel`, `funnel/run.rs`), so the future is dropped when the token
//! fires, and the exit drain waits for the registrants within the drain share of the budget. It proves from outside that the
//! launch settled inside the bound, every registrant (comet's, the runner's) was released in time, comet's process no longer
//! exists and the game's still does. The game is killed at the end of the test; nothing outlives the binary.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::RecordingEmitter;
use gamelib_gog::auth::credentials;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::launch::{GogHooks, LaunchHosts, LaunchSource};
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::parse::output::{login, Login};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};
use gamelib_launch::hooks::{LaunchHookArgs, ManagerHooks};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::RunnerName;
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::json;

const APP: &str = "1000000001";
const TITLE: &str = "Oracle Quest";

/// A case directory the stub replays (nothing printed) and then holds until it is killed.
fn held_case(dir: &Path, name: &str) -> PathBuf {
    let case = dir.join(name);
    std::fs::create_dir_all(&case).unwrap();
    std::fs::write(case.join("chunks.json"), "[]").unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "hold": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

/// The shell's side of the hooks: this context, and the process env that names comet's case and spawn file.
struct Source {
    ctx: Arc<GogCtx>,
    host: RunnerHost,
}

impl LaunchSource for Source {
    fn ctx(&self) -> Option<Arc<GogCtx>> {
        Some(self.ctx.clone())
    }

    fn hosts(&self) -> LaunchHosts {
        LaunchHosts {
            runner: self.host.clone(),
            ..LaunchHosts::default()
        }
    }

    fn cli_no_gui(&self) -> bool {
        false
    }
}

fn pids(file: &Path) -> Vec<u32> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

async fn wait_for_pid(file: &Path, what: &str) -> u32 {
    let waited = Instant::now();
    loop {
        if let Some(pid) = pids(file).first() {
            return *pid;
        }
        assert!(
            waited.elapsed() < Duration::from_secs(30),
            "{what} never started"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn kill(pid: u32) {
    let _ = std::process::Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn at_exit_the_launch_settles_in_the_bound_comet_is_gone_and_the_game_is_not() {
    let home = FakeHome::new("gog-shutdown-comet-");
    let root = home.root().to_path_buf();
    std::fs::write(
        root.join("config.json"),
        json!({
            "version": "v0",
            "defaultSettings": { "altGogdlBin": common::STUB, "altCometBin": common::STUB },
        })
        .to_string(),
    )
    .unwrap();
    let (comet_spawns, game_spawns) = (root.join("comet-spawns.txt"), root.join("game-spawns.txt"));
    // The game's own env (a later source than the process's) names the game's case and spawn file; the process's names comet's.
    let game_case = held_case(&root, "game-held");
    std::fs::create_dir_all(root.join("GamesConfig")).unwrap();
    std::fs::write(
        root.join("GamesConfig").join(format!("{APP}.json")),
        json!({
            "version": "v0",
            APP: {
                "enviromentOptions": [
                    { "key": "GAMELIB_GOG_STUB_CASE", "value": game_case.to_string_lossy() },
                    { "key": "GAMELIB_GOG_STUB_SPAWNS", "value": game_spawns.to_string_lossy() },
                ],
            },
        })
        .to_string(),
    )
    .unwrap();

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
            global().clone(),
        )
        .with_online(true)
        .with_emitter(Arc::new(RecordingEmitter::new())),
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
        global().clone(),
        Arc::new(ReqwestHttp::new()),
    ));
    let ctx = GogCtx::new(
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info)),
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Mac,
    );

    // The game, installed and native; the stored user and the cached credentials comet needs.
    let install_path = root.join("home/Games").join(TITLE);
    std::fs::create_dir_all(&install_path).unwrap();
    let record = json!({
        "platform": "osx", "executable": "", "install_path": install_path.to_string_lossy(),
        "install_size": "1 GB", "is_dlc": false, "version": "1.0", "appName": APP,
        "installedDLCs": [], "language": "en-US", "buildId": "1000", "installedWithDLCs": false,
    });
    let entry = json!({
        "runner": "gog", "app_name": APP, "title": TITLE, "art_cover": "", "art_square": "",
        "folder_name": TITLE, "install": {}, "is_installed": false, "canRunOffline": false,
    });
    cache(&ctx, GogCache::Library)
        .unwrap()
        .set("games", Json::from(json!([entry])))
        .unwrap();
    store(&ctx, GogStore::Installed)
        .unwrap()
        .set("installed", Json::from(json!([record])))
        .unwrap();
    refresh_installed(&ctx);
    store(&ctx, GogStore::Config)
        .unwrap()
        .set(
            "userData",
            Json::from(json!({
                "userId": "gamelib-stub-user", "username": "gamelib-stub-name",
                "galaxyUserId": "gamelib-stub-user",
            })),
        )
        .unwrap();
    let Login::Accepted(data) = login(
        r#"{"access_token": "gamelib-stub-access", "refresh_token": "gamelib-stub-refresh", "user_id": "gamelib-stub-user", "expires_in": 3600}"#,
    ) else {
        panic!("the credentials text is accepted");
    };
    credentials::seed_from_login(&ctx, &data);

    let mut env: std::collections::BTreeMap<String, String> = home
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
        held_case(&root, "comet-held")
            .to_string_lossy()
            .into_owned(),
    );
    env.insert(
        "GAMELIB_GOG_STUB_SPAWNS".to_string(),
        comet_spawns.to_string_lossy().into_owned(),
    );
    let hooks = GogHooks::new(Arc::new(Source {
        ctx: Arc::new(ctx),
        host: RunnerHost {
            env,
            path: String::new(),
        },
    }));
    let args = LaunchHookArgs {
        launch_arguments: None,
        args: None,
        skip_version_check: None,
        log: LogHandOffWire {
            target: LogTargetWire {
                kind: "game",
                app_name: APP.to_string(),
                runner: "gog",
                log_type: "launch",
            },
            disabled: false,
            rotate: true,
        },
    };

    // The funnel's own race: the launch against the shutdown token.
    let token = global().token();
    let launch = hooks.launch(RunnerName::Gog, APP, args);
    let raced = async {
        let started = Instant::now();
        tokio::select! {
            biased;
            _ = token.cancelled() => ("shutdown", started.elapsed()),
            _ = launch => ("answered", started.elapsed()),
        }
    };
    let driver = async {
        let game = wait_for_pid(&game_spawns, "the game").await;
        let comet = wait_for_pid(&comet_spawns, "comet").await;
        assert!(common::pid_alive(game), "the game runs before the exit");
        assert!(common::pid_alive(comet), "comet runs before the exit");
        // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
        let began = Instant::now();
        let still_held =
            tokio::task::spawn_blocking(|| global().drain(ExitBudget::DEFAULT.drain_budget()))
                .await
                .unwrap();
        (game, comet, still_held, began.elapsed())
    };
    let ((how, settled_in), (game, comet, still_held, drained_in)) = tokio::join!(raced, driver);

    let game_alive = common::pid_alive(game);
    let verdict = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_eq!(how, "shutdown", "the launch was ended by the token");
        assert!(
            settled_in < ExitBudget::DEFAULT.drain_budget(),
            "the launch settled in {settled_in:?}"
        );
        assert!(
            still_held.is_empty(),
            "work was still registered at the exit deadline: {still_held:?}"
        );
        assert!(
            drained_in < ExitBudget::DEFAULT.drain_budget(),
            "{drained_in:?}"
        );
        assert!(game_alive, "the game (pid {game}) did not outlive the exit");
    }));
    // Comet is a helper of the launch: gone once the exit drain finished.
    let waited = Instant::now();
    while common::pid_alive(comet) && waited.elapsed() < Duration::from_secs(5) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let comet_alive = common::pid_alive(comet);
    // Nothing outlives this test: the game is the user's process by design, so the test ends it.
    kill(game);
    kill(comet);
    if let Err(failure) = verdict {
        std::panic::resume_unwind(failure);
    }
    assert!(!comet_alive, "comet (pid {comet}) outlived the exit");
}
