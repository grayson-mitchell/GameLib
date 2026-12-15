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
//!
//! The test runs the host's own context (`common::host_contexts`: Windows with a `windows` build on a Windows host, Mac with an
//! `osx` build elsewhere), because for a non-Windows context `call_runner` spawns `./<bin>` with the runner folder as
//! `current_dir` and CreateProcessW resolves a relative program against the parent's working directory. A red on any leg names
//! its cause: the assertion message carries the launch's own answer, the instants (game pid seen, comet pid seen, drain begun,
//! settled) and the `Gog` log lines.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_engine::ctx::{EngineCtx, EnginePaths};
use gamelib_engine::testing::RecordingEmitter;
use gamelib_gog::auth::credentials;
use gamelib_gog::ctx::{GogCtx, GogPaths};
use gamelib_gog::launch::{GogHooks, LaunchHosts, LaunchSource};
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::parse::output::{login, Login};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_info::ctx::{InfoCtx, InfoPaths};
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

/// The pids the driver has seen (0: not yet), so the race can say what each process was at the instant it settled.
static GAME_PID: AtomicU32 = AtomicU32::new(0);
static COMET_PID: AtomicU32 = AtomicU32::new(0);

/// What a process is right now, for a failure message: whether it counts as alive and, where `/proc` has it, its state letter.
fn describe(pid: &AtomicU32) -> String {
    let pid = pid.load(Ordering::SeqCst);
    if pid == 0 {
        return "pid not seen yet".to_string();
    }
    let state = std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| {
            let rest = &stat[stat.rfind(')')? + 1..];
            rest.trim_start().chars().next()
        })
        .map_or_else(|| "?".to_string(), |c| c.to_string());
    format!("pid {pid} alive={} state={state}", common::pid_alive(pid))
}

async fn wait_for_pid(file: &Path, what: &str) -> u32 {
    let waited = Instant::now();
    loop {
        if let Some(pid) = pids(file).first() {
            return *pid;
        }
        assert!(
            waited.elapsed() < Duration::from_secs(30),
            "{what} never started; the stub failed to start: {}",
            common::stub_failures()
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn at_exit_the_launch_settles_in_the_bound_comet_is_gone_and_the_game_is_not() {
    let (engine_platform, info_platform, gog_platform, build) = common::host_contexts();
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
            engine_platform,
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
        info_platform,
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
    let log = Arc::new(common::RecordingLog::default());
    let ctx = GogCtx::new(
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(log.clone())),
        GogPaths::derive(&root, &root, &root.join("tools")),
        gog_platform,
    );

    // The game, installed and native to this host; the stored user and the cached credentials comet needs.
    let install_path = root.join("home/Games").join(TITLE);
    std::fs::create_dir_all(&install_path).unwrap();
    let record = json!({
        "platform": build, "executable": "", "install_path": install_path.to_string_lossy(),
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
    // A Windows launch applies no game-settings env (the TS skips `setupEnvVars` there), so the game's case and spawn file ride the
    // process env too, and comet's carry the `COMET` names the stub prefers when it is run as comet.
    if cfg!(windows) {
        env.insert(
            "GAMELIB_GOG_STUB_CASE".to_string(),
            game_case.to_string_lossy().into_owned(),
        );
        env.insert(
            "GAMELIB_GOG_STUB_SPAWNS".to_string(),
            game_spawns.to_string_lossy().into_owned(),
        );
    }
    env.insert(
        "GAMELIB_GOG_STUB_COMET_CASE".to_string(),
        held_case(&root, "comet-held")
            .to_string_lossy()
            .into_owned(),
    );
    env.insert(
        "GAMELIB_GOG_STUB_COMET_SPAWNS".to_string(),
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

    // The funnel's own race: the launch against the shutdown token. The race keeps the launch's own answer when it is the
    // launch that finished, and when (from the test's start) each instant fell.
    //
    // The launch itself ends on that token: its game wait (`Ended::Shutdown`) and comet's `alongside` both watch it, so the
    // launch's completion is a consequence of the cancel, and a cancel that lands part-way through one poll of this
    // `select!` is seen by the launch branch after the token branch was polled and found pending (CI run 49218031543,
    // macos-latest: the launch settled 1.8 ms after the drain began, with its comet abort and stop logged). Which branch
    // `select!` reports then is poll order, not cause. The launch's branch therefore names its own cause by the token's state
    // at the moment it finished: the token fired (it ended because of the exit) or it had not (it ended on its own, which is
    // the defect this test exists to catch). The token only ever goes from not fired to fired, so the reading cannot lie.
    let t0 = Instant::now();
    let token = global().token();
    let launch = hooks.launch(RunnerName::Gog, APP, args);
    let raced = async {
        let started = Instant::now();
        let (how, answer) = tokio::select! {
            biased;
            _ = token.cancelled() => ("shutdown", String::from("no answer: the token fired first")),
            answer = launch => {
                let how = if token.is_cancelled() { "shutdown" } else { "answered" };
                let answer = answer
                    .map(|reply| format!("launched={} rotated={}", reply.launched, reply.rotated))
                    .map_err(|e| format!("hook failed: {}", e.0));
                (how, format!("{answer:?}"))
            }
        };
        let probes = format!(
            "game {}; comet {}; token cancelled: {}",
            describe(&GAME_PID),
            describe(&COMET_PID),
            token.is_cancelled()
        );
        (how, started.elapsed(), t0.elapsed(), answer, probes)
    };
    let driver = async {
        let game = wait_for_pid(&game_spawns, "the game").await;
        GAME_PID.store(game, Ordering::SeqCst);
        let game_seen = t0.elapsed();
        let comet = wait_for_pid(&comet_spawns, "comet").await;
        COMET_PID.store(comet, Ordering::SeqCst);
        let comet_seen = t0.elapsed();
        assert!(common::pid_alive(game), "the game runs before the exit");
        assert!(common::pid_alive(comet), "comet runs before the exit");
        // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
        let began = Instant::now();
        let drain_begun = t0.elapsed();
        let still_held =
            tokio::task::spawn_blocking(|| global().drain(ExitBudget::DEFAULT.drain_budget()))
                .await
                .unwrap();
        (
            game,
            comet,
            still_held,
            began.elapsed(),
            game_seen,
            comet_seen,
            drain_begun,
        )
    };
    let (
        (how, settled_in, settled_at, answer, probes),
        (game, comet, still_held, drained_in, game_seen, comet_seen, drain_begun),
    ) = tokio::join!(raced, driver);

    let game_alive = common::pid_alive(game);
    // What the launch logged, so a red says why: the `Gog` lines, in order.
    let gog_lines = log
        .all()
        .into_iter()
        .filter(|line| line.contains("[Gog]"))
        .map(|line| line.chars().take(200).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n  ");
    let why = format!(
        "the launch was ended by the token: the race settled `{how}` (the launch's own answer: {answer}) at {settled_at:?}, where {probes}; \
         the game's pid was seen at {game_seen:?}, comet's at {comet_seen:?}, the drain began at {drain_begun:?}; \
         the game was {} after the drain; the Gog log:\n  {gog_lines}",
        if game_alive { "alive" } else { "gone" },
    );
    let verdict = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_eq!(how, "shutdown", "{why}");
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
    common::kill_pid(game);
    common::kill_pid(comet);
    if let Err(failure) = verdict {
        std::panic::resume_unwind(failure);
    }
    assert!(!comet_alive, "comet (pid {comet}) outlived the exit");
}
