//! The GOG launch over the real stub process (92-24, 92-26, D-13, D-17): `launch::launch` for a native mac game runs gogdl as a
//! Game (`SpawnClass::Game`: the user's own process, which outlives GameLib's helpers) and answers launched, directly (92-24's
//! tracer) and through `GogHooks::launch`, the funnel's entry (92-26's).
//!
//! The first tracer builds a [`LaunchRequest`] directly and awaits `launch::launch` over the production steps. gogdl is the stub binary: the transcript it replays is picked through the game's own settings env
//! (`enviromentOptions`, which the production `setupEnvVars` hands the run), so the case reaches the child the way a user's
//! environment variable would. A recording runner sits over the production seam and keeps what each call was handed.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths};
use gamelib_engine::testing::RecordingEmitter;
use gamelib_gog::auth::credentials;
use gamelib_gog::ctx::{GogCtx, GogPaths};
use gamelib_gog::launch::{
    self, GamelibLaunchSteps, GogHooks, LaunchHosts, LaunchRequest, LaunchSource,
};
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::parse::output::{login, Login};
use gamelib_gog::runner::{CallRunnerSeam, GogRunner, SeamFuture};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::golden_dir;
use gamelib_info::ctx::{InfoCtx, InfoPaths};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};
use gamelib_launch::hooks::{HookError, LaunchHookArgs, ManagerHooks};
use gamelib_launch::runner::call_runner::{
    abort_run, ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg,
};
use gamelib_launch::runner::stream::{LaunchLogSink, LogHandOff, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_log::frame::FrameTarget;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const APP: &str = "1000000001";
const TITLE: &str = "Oracle Quest";

/// Keeps every line the launch logs to `gamelib.log`, and apart from them what it sends to a runner's own log.
#[derive(Default)]
struct Lines(Mutex<Vec<String>>, Mutex<String>);

impl LaunchLogSink for Lines {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, batches: Vec<TargetBatch>) {
        let mut written = self.1.lock().unwrap();
        for entry in batches.into_iter().flat_map(|batch| batch.entries) {
            if let Entry::Raw(text) = entry {
                written.push_str(&text);
            }
        }
    }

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

/// What the stub does as the game.
#[derive(Clone, Copy)]
enum GameCase {
    /// The synthetic clean exit the golden recorded (D-05): the real capture's own exit is the sandbox failure of the machine it
    /// was taken on.
    CleanExit,
    /// An exit with an error.
    Fails,
    /// Runs until it is killed.
    Held,
}

/// A case directory the stub replays (nothing printed) and then holds until it is killed.
fn held_case(dir: &std::path::Path, name: &str) -> PathBuf {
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

struct World {
    /// The build word the seeded game carries: `osx` on macOS and Linux (the recorded native-mac path), `windows` on a
    /// Windows host.
    build: &'static str,
    home: FakeHome,
    ctx: GogCtx,
    runner: Arc<Recording>,
    lines: Arc<Lines>,
    record: PathBuf,
    /// What the stub, run as comet, is told (host env: the case and the file it notes its pid in), when comet is on.
    comet_env: Vec<(String, String)>,
    /// What the game's settings env carries, which a Windows launch does not apply (the TS skips `setupEnvVars` there): on a
    /// Windows host the process env carries it instead, and the stub tells comet's run from the game's by its command line.
    game_env: Vec<(String, String)>,
    comet_spawns: PathBuf,
    game_spawns: PathBuf,
}

fn world(platform_dir: &str) -> World {
    let _ = platform_dir;
    world_with(GameCase::CleanExit, false)
}

/// A world whose game is `game`, on the host's own context (`common::host_contexts`): a Mac context with an `osx` build on
/// macOS and Linux, a Windows context with a `windows` build on a Windows host. For a non-Windows context `call_runner`
/// spawns `./<bin>` with the runner folder as `current_dir`, and CreateProcessW resolves a relative program against the
/// parent's working directory, not the child's (the D-47 note at `program_to_spawn`), so a Mac context cannot start the stub
/// on a Windows host. Production always builds the context from the host, so this is the real configuration there too. A
/// native Windows launch owes no setup (the prefix hook runs only for a game that is not native), so the record needs no
/// setup field.
///
/// With `comet` on, the stored user and cached credentials comet needs are there and the stub is
/// the comet binary too. The comet case rides the host env (the process's), the game's own the game's settings env, a later
/// source: so the same stub binary is two different processes.
fn world_with(game: GameCase, comet: bool) -> World {
    let (engine_platform, info_platform, gog_platform, build) = common::host_contexts();
    let home = FakeHome::new("gog-launch-");
    let root = home.root().to_path_buf();
    // The user's alternative binaries: what `getGOGdlBin` and `getCometBin` read first.
    std::fs::write(
        root.join("config.json"),
        json!({
            "version": "v0",
            "defaultSettings": { "altGogdlBin": common::STUB, "altCometBin": common::STUB },
        })
        .to_string(),
    )
    .unwrap();
    let record = root.join("record.json");
    let comet_spawns = root.join("comet-spawns.txt");
    let game_spawns = root.join("game-spawns.txt");
    // The game's own settings: the stub's case, record file and spawn file ride the settings env.
    let case = match game {
        GameCase::CleanExit => common::scripted_case(&root, "launch-exits-cleanly", "", "", 0),
        GameCase::Fails => common::scripted_case(&root, "launch-fails", "", "boom\n", 1),
        GameCase::Held => held_case(&root, "launch-held"),
    };
    if comet && !matches!(game, GameCase::Held) {
        // A game that ends at once has comet stopped, on a slow host before the stub run as comet has noted its pid.
        let code = i32::from(matches!(game, GameCase::Fails));
        std::fs::write(
            case.join("meta.json"),
            json!({ "exit": { "code": code, "signal": null }, "waitFor": comet_spawns.to_string_lossy() })
                .to_string(),
        )
        .unwrap();
    }
    std::fs::create_dir_all(root.join("GamesConfig")).unwrap();
    std::fs::write(
        root.join("GamesConfig").join(format!("{APP}.json")),
        json!({
            "version": "v0",
            APP: {
                "enviromentOptions": [
                    { "key": "GAMELIB_GOG_STUB_CASE", "value": case.to_string_lossy() },
                    { "key": "GAMELIB_GOG_STUB_RECORD", "value": record.to_string_lossy() },
                    { "key": "GAMELIB_GOG_STUB_SPAWNS", "value": game_spawns.to_string_lossy() },
                ],
            },
        })
        .to_string(),
    )
    .unwrap();
    let mut game_env = vec![
        (
            "GAMELIB_GOG_STUB_CASE".to_string(),
            case.to_string_lossy().into_owned(),
        ),
        (
            "GAMELIB_GOG_STUB_SPAWNS".to_string(),
            game_spawns.to_string_lossy().into_owned(),
        ),
    ];
    if !comet {
        // Comet's run would overwrite the one record file.
        game_env.push((
            "GAMELIB_GOG_STUB_RECORD".to_string(),
            record.to_string_lossy().into_owned(),
        ));
    }
    let comet_env = if comet {
        vec![
            (
                "GAMELIB_GOG_STUB_COMET_CASE".to_string(),
                held_case(&root, "comet-held")
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "GAMELIB_GOG_STUB_COMET_SPAWNS".to_string(),
                comet_spawns.to_string_lossy().into_owned(),
            ),
        ]
    } else {
        Vec::new()
    };
    let emitter = Arc::new(RecordingEmitter::new());
    let lines = Arc::new(Lines::default());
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
        info_platform,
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
        gog_platform,
    )
    .with_runner(runner.clone());
    let world = World {
        build,
        home,
        ctx,
        runner,
        lines,
        record,
        comet_env,
        game_env,
        comet_spawns,
        game_spawns,
    };
    if comet {
        world.seed_comet_user();
    }
    world
}

impl World {
    fn install_path(&self) -> PathBuf {
        self.home.root().join("home/Games").join(TITLE)
    }

    /// A native game (this host's build word) in the library and in the installed list, its folder on disk.
    fn seed_native_game(&self) {
        std::fs::create_dir_all(self.install_path()).unwrap();
        let record = json!({
            "platform": self.build,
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

    /// The stored user (comet's `--username`) and the cached credentials (comet's tokens): no `gogdl auth` runs.
    fn seed_comet_user(&self) {
        self.seed_comet_account(
            "gamelib-stub-access",
            "gamelib-stub-refresh",
            "gamelib-stub-user",
            "gamelib-stub-name",
        );
    }

    /// [`World::seed_comet_user`] with the four values comet is handed.
    fn seed_comet_account(&self, access: &str, refresh: &str, user_id: &str, username: &str) {
        store(&self.ctx, GogStore::Config)
            .unwrap()
            .set(
                "userData",
                Json::from(json!({
                    "userId": user_id,
                    "username": username,
                    "galaxyUserId": user_id,
                })),
            )
            .unwrap();
        let credentials = json!({
            "access_token": access,
            "refresh_token": refresh,
            "user_id": user_id,
            "expires_in": 3600,
        })
        .to_string();
        let Login::Accepted(data) = login(&credentials) else {
            panic!("the credentials text is accepted");
        };
        credentials::seed_from_login(&self.ctx, &data);
    }

    /// The pids a stub spawn file names, in order.
    fn pids(file: &std::path::Path) -> Vec<u32> {
        std::fs::read_to_string(file)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.trim().parse().ok())
            .collect()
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
        env.extend(self.comet_env.iter().cloned());
        if cfg!(windows) {
            env.extend(self.game_env.iter().cloned());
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
        let failures = common::stub_failures();
        let lines = self.lines.0.lock().unwrap().join("\n");
        if failures.is_empty() {
            lines
        } else {
            format!("{lines}\nthe stub failed to start: {failures}")
        }
    }
}

/// The argv of the native launch golden for this host's build (`launch--darwin--native`, or `launch--win32--native` on a
/// Windows host), with its two paths made real.
fn golden_argv(world: &World) -> Vec<String> {
    let name = if world.build == "windows" {
        "launch--win32--native.json"
    } else {
        "launch--darwin--native.json"
    };
    let path = golden_dir("launch").join(name);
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

// ---------------------------------------------------------------------------------------------------------
// GogHooks (92-26)
// ---------------------------------------------------------------------------------------------------------

/// What the shell would hand `GogHooks`: this world's context, the process hosts and the steps the production way.
struct Source {
    ctx: Arc<GogCtx>,
    hosts: LaunchHosts,
}

impl LaunchSource for Source {
    fn ctx(&self) -> Option<Arc<GogCtx>> {
        Some(self.ctx.clone())
    }

    fn hosts(&self) -> LaunchHosts {
        self.hosts.clone()
    }

    fn cli_no_gui(&self) -> bool {
        false
    }
}

/// The `launch` frame the funnel sends for `app`.
fn hook_args(app: &str) -> LaunchHookArgs {
    LaunchHookArgs {
        launch_arguments: None,
        args: None,
        skip_version_check: None,
        log: LogHandOffWire {
            target: LogTargetWire {
                kind: "game",
                app_name: app.to_string(),
                runner: "gog",
                log_type: "launch",
            },
            disabled: false,
            rotate: true,
        },
    }
}

impl World {
    fn hooks(&self) -> GogHooks {
        GogHooks::new(Arc::new(Source {
            ctx: Arc::new(self.ctx.clone()),
            hosts: self.steps_hosts(),
        }))
    }

    fn steps_hosts(&self) -> LaunchHosts {
        LaunchHosts {
            runner: self.request().host,
            ..LaunchHosts::default()
        }
    }
}

/// The tracer of 92-26: the funnel's entry, `GogHooks::launch`, composes the same launch over the stub: a Game spawn, its exit,
/// `{ launched: true }`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tracer_gog_hooks_launch_runs_gogdl_as_a_game_and_answers_launched() {
    let world = world("darwin");
    world.seed_native_game();
    let reply = answers_within(
        &world,
        "the launch",
        world.hooks().launch(RunnerName::Gog, APP, hook_args(APP)),
    )
    .await
    .unwrap_or_else(|e| panic!("the hook failed ({}): {}", e.0, world.logged()));

    let calls = world.runner.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1, "one gogdl call: {}", world.logged());
    let class = match calls[0].spawn_class {
        SpawnClassArg::Game => "game",
        SpawnClassArg::Helper => "helper",
    };
    println!(
        "tracer gog hooks launch launched={} class={class}",
        reply.launched
    );
    assert!(reply.launched, "{}", world.logged());
    assert!(reply.rotated, "the launch log took the rotation");
    assert_eq!(class, "game");
    assert_eq!(calls[0].command_parts, golden_argv(&world));
}

/// T-92-144: an app name that starts with `-` is refused before any launch runs, so it never reaches gogdl as an option; no
/// error text crosses, and another runner's name is `unavailable`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dash_name_is_failed_before_anything_runs_and_another_runner_is_unavailable() {
    let world = world("darwin");
    world.seed_native_game();
    let hooks = world.hooks();
    for name in ["--version", "-x", ""] {
        let answer = hooks
            .launch(RunnerName::Gog, name, hook_args(name))
            .await
            .map(|_| ());
        assert_eq!(answer, Err(HookError("failed")), "{name:?}");
    }
    let other = hooks
        .launch(RunnerName::Legendary, APP, hook_args(APP))
        .await
        .map(|_| ());
    assert_eq!(other, Err(HookError("unavailable")));
    assert!(world.runner.calls.lock().unwrap().is_empty(), "nothing ran");
    assert!(world.logged().is_empty(), "no line: {}", world.logged());
}

// ---------------------------------------------------------------------------------------------------------
// Comet and the game's end (T-92-136, D-17)
// ---------------------------------------------------------------------------------------------------------

/// How long a wait on a stub process may take before the test gives up and says what it saw.
const ANSWER_DEADLINE: std::time::Duration = std::time::Duration::from_secs(60);

/// A launch that has not answered by [`ANSWER_DEADLINE`] fails the test with what is known, instead of holding the CI leg until
/// its step limit (a Windows leg did, and its log was lost with it). The text goes straight to stderr as well, past libtest's
/// capture, which prints only once every test has ended. A second thread ends the whole binary after a longer while, so a runtime
/// that cannot drop (a pipe read that never sees its end) cannot hold the leg either.
async fn answers_within<T>(
    world: &World,
    what: &str,
    wait: impl std::future::Future<Output = T>,
) -> T {
    use std::io::Write;
    static WATCHDOG: std::sync::Once = std::sync::Once::new();
    WATCHDOG.call_once(|| {
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(240));
            let _ = writeln!(
                std::io::stderr(),
                "launch_stub: the binary is still running after 240 s; ending it"
            );
            std::process::exit(1);
        });
    });
    match tokio::time::timeout(ANSWER_DEADLINE, wait).await {
        Ok(answer) => answer,
        Err(_) => {
            let alive = |file: &std::path::Path| {
                World::pids(file)
                    .into_iter()
                    .map(|pid| (pid, common::pid_alive(pid)))
                    .collect::<Vec<_>>()
            };
            let text = format!(
                "{what} never answered. comet spawns (pid, alive) {:?}, game spawns {:?}. Log: {}",
                alive(&world.comet_spawns),
                alive(&world.game_spawns),
                world.logged()
            );
            let _ = writeln!(std::io::stderr(), "launch_stub: {text}");
            panic!("{text}");
        }
    }
}

/// Waits for `file` to name `count` pids and answers them.
async fn wait_for_pids(file: &std::path::Path, count: usize) -> Vec<u32> {
    let waited = std::time::Instant::now();
    loop {
        let pids = World::pids(file);
        if pids.len() >= count {
            return pids;
        }
        assert!(
            waited.elapsed() < std::time::Duration::from_secs(30),
            "the stub never started; the stub failed to start: {}",
            common::stub_failures()
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

/// Ends a stub process when dropped, so a test that fails with a held game running leaves nothing behind.
struct KillOnDrop(u32);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        common::kill_pid(self.0);
    }
}

/// Waits for `pid` to be gone.
async fn wait_gone(pid: u32, what: &str) {
    let waited = std::time::Instant::now();
    while common::pid_alive(pid) {
        assert!(
            waited.elapsed() < std::time::Duration::from_secs(10),
            "{what} (pid {pid}) is still running"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// D-17: comet is a helper of this launch. When the game exits, comet's process is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn comet_pid_is_gone_when_the_game_exits() {
    let world = world_with(GameCase::CleanExit, true);
    world.seed_native_game();
    let reply = answers_within(
        &world,
        "the launch",
        world.hooks().launch(RunnerName::Gog, APP, hook_args(APP)),
    )
    .await
    .unwrap_or_else(|e| panic!("the hook failed ({}): {}", e.0, world.logged()));
    assert!(reply.launched, "{}", world.logged());
    assert!(
        world.logged().contains("Launching Comet!"),
        "{}",
        world.logged()
    );
    let comet = wait_for_pids(&world.comet_spawns, 1).await;
    assert_eq!(comet.len(), 1, "one comet");
    let game = wait_for_pids(&world.game_spawns, 1).await;
    assert_ne!(comet[0], game[0], "comet and the game are two processes");
    wait_gone(comet[0], "comet").await;
    wait_gone(game[0], "the game").await;
}

/// The account comet is told about (`--user-id`, `--username`) is in none of its lines in `gamelib.log`, and neither are
/// its tokens: the flags stay readable, their values do not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn comets_start_and_abort_lines_name_no_account_and_no_token() {
    let world = world_with(GameCase::CleanExit, true);
    world.seed_native_game();
    let reply = answers_within(
        &world,
        "the launch",
        world.hooks().launch(RunnerName::Gog, APP, hook_args(APP)),
    )
    .await
    .unwrap_or_else(|e| panic!("the hook failed ({}): {}", e.0, world.logged()));
    assert!(reply.launched, "{}", world.logged());
    let comet = wait_for_pids(&world.comet_spawns, 1).await;
    wait_gone(comet[0], "comet").await;

    let logged = world.logged();
    for opening in ["Running command", "Abort command"] {
        assert!(
            logged.lines().any(|line| line.contains(opening)
                && line.contains("--user-id")
                && line.contains("--username")),
            "no {opening} line for comet: {logged}"
        );
    }
    for planted in [
        "gamelib-stub-user",
        "gamelib-stub-name",
        "gamelib-stub-access",
        "gamelib-stub-refresh",
    ] {
        assert!(!logged.contains(planted), "{planted} is logged: {logged}");
    }
}

/// What comet prints goes to its own log with the user id replaced, as `start` hands it to the sink: comet names the
/// user in the URL of a request that failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_user_id_in_what_comet_prints_is_redacted_in_its_log() {
    let world = world_with(GameCase::Held, true);
    world.seed_native_game();
    // The held comet of the world, made to print first.
    std::fs::write(
        world.home.root().join("comet-held").join("chunks.json"),
        json!([{
            "pipe": "stderr",
            "text": "error for url (https://gameplay.gog.com/users/gamelib-stub-user/sessions)\n",
            "delayMs": 0
        }])
        .to_string(),
    )
    .unwrap();
    let hooks = Arc::new(world.hooks());
    let launch = tokio::spawn({
        let hooks = hooks.clone();
        async move { hooks.launch(RunnerName::Gog, APP, hook_args(APP)).await }
    });
    let game = wait_for_pids(&world.game_spawns, 1).await;
    let comet = wait_for_pids(&world.comet_spawns, 1).await;
    let _cleanup = (KillOnDrop(game[0]), KillOnDrop(comet[0]));
    let written = || world.lines.1.lock().unwrap().clone();
    let waited = std::time::Instant::now();
    while !written().contains("/sessions)") {
        assert!(
            waited.elapsed() < std::time::Duration::from_secs(10),
            "comet's line never reached its log: {}",
            world.logged()
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    while !abort_run(&world.ctx.launch, APP).await {
        assert!(
            waited.elapsed() < std::time::Duration::from_secs(20),
            "the game's run is never registered: {}",
            world.logged()
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    answers_within(&world, "the aborted launch", launch)
        .await
        .unwrap()
        .unwrap();
    wait_gone(comet[0], "comet").await;

    let written = written();
    assert!(written.contains("/users/<redacted>/sessions)"), "{written}");
    assert!(!written.contains("gamelib-stub-user"), "{written}");
}

/// Quick 261230-qo8: a GOG token, id or name can begin with a dash, and comet reads an argument of its own that does as
/// an option. Each value is joined to its flag in one argument, and no log shows one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn comet_is_handed_values_that_begin_with_a_dash_and_no_log_shows_them() {
    const ACCESS: &str = "-Tgamelib-dash-access";
    const REFRESH: &str = "-gamelib-dash-refresh";
    const USER: &str = "-gamelib-dash-user";
    const NAME: &str = "-gamelib-dash-name";
    let mut world = world_with(GameCase::Held, true);
    world.seed_native_game();
    world.seed_comet_account(ACCESS, REFRESH, USER, NAME);
    let record = world.home.root().join("comet-record.json");
    world.comet_env.push((
        "GAMELIB_GOG_STUB_COMET_RECORD".to_string(),
        record.to_string_lossy().into_owned(),
    ));
    // The held comet, made to print what comet prints: it names the tokens and the user id, never the user name.
    std::fs::write(
        world.home.root().join("comet-held").join("chunks.json"),
        json!([{
            "pipe": "stderr",
            "text": format!("error: {ACCESS} {REFRESH} at /users/{USER}/sessions\n"),
            "delayMs": 0
        }])
        .to_string(),
    )
    .unwrap();
    let hooks = Arc::new(world.hooks());
    let launch = tokio::spawn({
        let hooks = hooks.clone();
        async move { hooks.launch(RunnerName::Gog, APP, hook_args(APP)).await }
    });
    let game = wait_for_pids(&world.game_spawns, 1).await;
    let comet = wait_for_pids(&world.comet_spawns, 1).await;
    let _cleanup = (KillOnDrop(game[0]), KillOnDrop(comet[0]));
    let written = || world.lines.1.lock().unwrap().clone();
    let waited = std::time::Instant::now();
    while !written().contains("/sessions") {
        assert!(
            waited.elapsed() < std::time::Duration::from_secs(10),
            "comet's line never reached its log: {}",
            world.logged()
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    while !abort_run(&world.ctx.launch, APP).await {
        assert!(
            waited.elapsed() < std::time::Duration::from_secs(20),
            "the game's run is never registered: {}",
            world.logged()
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    answers_within(&world, "the aborted launch", launch)
        .await
        .unwrap()
        .unwrap();
    wait_gone(comet[0], "comet").await;

    let recorded: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    assert_eq!(
        recorded["argv"],
        json!([
            format!("--access-token={ACCESS}"),
            format!("--refresh-token={REFRESH}"),
            format!("--user-id={USER}"),
            format!("--username={NAME}"),
            "--quit",
        ])
    );
    let logged = world.logged();
    for opening in ["Running command", "Abort command"] {
        let line = logged
            .lines()
            .find(|line| line.contains(opening) && line.contains("--quit"))
            .unwrap_or_else(|| panic!("no {opening} line for comet: {logged}"));
        for flag in [
            "--access-token",
            "--refresh-token",
            "--user-id",
            "--username",
        ] {
            assert!(line.contains(&format!("{flag}=<redacted>")), "{line}");
        }
    }
    let written = written();
    for planted in [ACCESS, REFRESH, USER, NAME] {
        assert!(!logged.contains(planted), "{planted} is logged: {logged}");
        assert!(!written.contains(planted), "{planted} is in {written}");
    }
}

/// D-17: and when the game errors.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn comet_pid_is_gone_when_the_game_errors() {
    let world = world_with(GameCase::Fails, true);
    world.seed_native_game();
    let reply = answers_within(
        &world,
        "the launch",
        world.hooks().launch(RunnerName::Gog, APP, hook_args(APP)),
    )
    .await
    .unwrap_or_else(|e| panic!("the hook failed ({}): {}", e.0, world.logged()));
    assert!(!reply.launched, "a game that errors did not launch");
    let comet = wait_for_pids(&world.comet_spawns, 1).await;
    let game = wait_for_pids(&world.game_spawns, 1).await;
    wait_gone(comet[0], "comet").await;
    wait_gone(game[0], "the game").await;
}

/// `abort_run(app)` ends a held game through `kill_game_tree`; the launch answers `true` (an abort is the user ending the game,
/// not a failed launch) and comet goes with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_abort_ends_a_held_game_and_the_launch_answers_launched() {
    let world = world_with(GameCase::Held, true);
    world.seed_native_game();
    let hooks = Arc::new(world.hooks());
    let launch = tokio::spawn({
        let hooks = hooks.clone();
        async move { hooks.launch(RunnerName::Gog, APP, hook_args(APP)).await }
    });
    let game = wait_for_pids(&world.game_spawns, 1).await;
    let comet = wait_for_pids(&world.comet_spawns, 1).await;
    let _cleanup = (KillOnDrop(game[0]), KillOnDrop(comet[0]));
    assert!(common::pid_alive(game[0]), "the held game is running");
    assert!(common::pid_alive(comet[0]), "comet is running");
    // A game is in the tracked registry, not the helper abort table: `abort_run` is the one call for a run of either class, and it
    // ends the game's tree through its own handle (`kill_game_tree`). It is registered a moment after the spawn: ask until it
    // answers.
    let waited = std::time::Instant::now();
    while !abort_run(&world.ctx.launch, APP).await {
        assert!(
            waited.elapsed() < std::time::Duration::from_secs(10),
            "the game's run is never registered under its app name (launch finished: {}): {}",
            launch.is_finished(),
            world.logged()
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let reply = answers_within(&world, "the aborted launch", launch)
        .await
        .unwrap()
        .unwrap();
    assert!(reply.launched, "{}", world.logged());
    wait_gone(game[0], "the held game").await;
    wait_gone(comet[0], "comet").await;
}

/// 91.1 review WR-01: in a Flatpak a game with no stored setting launches with GameMode on, the factory default there.
#[test]
fn a_flatpak_launch_reads_the_gamemode_default_as_on() {
    use gamelib_gog::launch::LaunchSteps;

    let world = world("osx");
    let ctx = world.ctx.clone();
    let game_mode = |ctx: gamelib_gog::ctx::GogCtx| {
        GamelibLaunchSteps::new(ctx, LaunchHosts::default()).game_settings("NeverConfigured")
            ["useGameMode"]
            .clone()
    };
    assert_eq!(game_mode(ctx.clone()), json!(false), "not a Flatpak");
    let mut flatpak = ctx;
    let mut launch = (*flatpak.launch).clone();
    launch.engine = gamelib_engine::testing::in_a_flatpak(&launch.engine);
    flatpak.launch = std::sync::Arc::new(launch);
    assert_eq!(game_mode(flatpak), json!(true), "a Flatpak");
}
