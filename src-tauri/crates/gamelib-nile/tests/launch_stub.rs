//! The nile launch over the real stub process (92.2-19, D-13, D-17): `nile_launch` runs nile as a `SpawnClass::Game` child
//! (the user's own process, which outlives GameLib's helpers) through the production seam, `CallRunnerSeam` over
//! `gamelib_launch::runner::call_runner`, against `gamelib-nile-stub`, the stand-in binary that replays a script.
//!
//! The stub is the user's alternative binary (`altNileBin`), so the crate resolves it the way it resolves the real one. A game
//! is native only on a Windows host, so these cases give the context the Windows platform: the launch then runs the production
//! prepare steps without a wine prefix. A recording runner sits over the production seam and keeps what each call was handed
//! before it passes the call on, so the spawn class the crate asked for is the thing asserted.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::sync::{Arc, Mutex};

use common::{scripted, Rig};
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_launch::runner::stream::{LogHandOff, OutputSink};
use gamelib_log::frame::FrameTarget;
use gamelib_nile::ctx::Platform;
use gamelib_nile::launch::{nile_launch, GamelibLaunchSteps, LaunchHosts, LaunchRequest};
use gamelib_nile::runner::{CallRunnerSeam, NileRunner, SeamFuture};
use serde_json::{json, Value};

const APP: &str = "amzn1.adg.product.oracle0001";
const TITLE: &str = "Oracle App";

/// Keeps what each call was handed, then runs it through the production seam.
struct ClassSpy {
    real: CallRunnerSeam,
    calls: Mutex<Vec<RunnerCallArgs>>,
}

impl NileRunner for ClassSpy {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        self.calls.lock().unwrap().push(args.clone());
        self.real.run(args, host, sink)
    }
}

/// A rig whose context is a Windows host, over the production seam and a spy on it, with the game installed.
struct World {
    rig: Rig,
    ctx: gamelib_nile::ctx::NileCtx,
    spy: Arc<ClassSpy>,
}

fn world() -> World {
    let rig = Rig::on_host_platform();
    let mut ctx = rig.ctx.clone();
    ctx.platform = Platform::Windows;
    let spy = Arc::new(ClassSpy {
        real: CallRunnerSeam::new(ctx.launch.clone()),
        calls: Mutex::new(Vec::new()),
    });
    let ctx = ctx.with_runner(spy.clone());

    // The game, as nile's own files hold it.
    let install = rig.home.root().join("Games").join(TITLE);
    std::fs::create_dir_all(&install).unwrap();
    std::fs::create_dir_all(&ctx.paths.nile_config).unwrap();
    let entry = json!({
        "id": APP,
        "product": {
            "id": APP,
            "title": TITLE,
            "productDetail": {
                "iconUrl": "https://example.invalid/icon.png",
                "details": {
                    "developer": "Synthetic Dev",
                    "publisher": "Synthetic Pub",
                    "releaseDate": "2020-01-01",
                    "shortDescription": "A synthetic game",
                    "genres": ["Synthetic"],
                }
            }
        }
    });
    std::fs::write(&ctx.paths.library_json, json!([entry]).to_string()).unwrap();
    std::fs::write(
        &ctx.paths.installed_json,
        json!([{ "id": APP, "version": "1.0.0", "path": install.to_string_lossy(), "size": 1024 }])
            .to_string(),
    )
    .unwrap();
    gamelib_nile::library::load::refresh_installed(&ctx);
    World { rig, ctx, spy }
}

impl World {
    fn request(&self, script: &std::path::Path) -> LaunchRequest {
        let host: RunnerHost = serde_json::from_value(self.rig.host(script)).unwrap();
        LaunchRequest {
            app_name: APP.to_string(),
            launch_arguments: None,
            args: Vec::new(),
            no_gui: false,
            log: LogHandOff {
                target: FrameTarget {
                    kind: "game".to_string(),
                    app_name: Some(APP.to_string()),
                    runner: Some("nile".to_string()),
                    log_type: Some("launch".to_string()),
                },
                disabled: false,
                rotate: true,
            },
            host,
        }
    }

    fn steps(&self, request: &LaunchRequest) -> GamelibLaunchSteps {
        GamelibLaunchSteps::new(
            self.ctx.clone(),
            LaunchHosts {
                runner: request.host.clone(),
                ..LaunchHosts::default()
            },
        )
    }
}

fn class_of(args: &RunnerCallArgs) -> &'static str {
    match args.spawn_class {
        SpawnClassArg::Game => "game",
        SpawnClassArg::Helper => "helper",
    }
}

/// The tracer: a launch runs the stub as a Game, hands it the argv `nileLaunchCommandParts` builds and answers launched.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tracer_a_launch_runs_nile_as_a_game_and_answers_launched() {
    let world = world();
    let script = scripted(world.rig.tmp.path(), "launch", "", "Launching\n", 0);
    let request = world.request(&script);
    let steps = world.steps(&request);

    let outcome = nile_launch(&world.ctx, &steps, request).await;

    let calls = world.spy.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1, "one nile call");
    let class = class_of(&calls[0]);
    println!(
        "tracer nile launch launched={} class={class}",
        outcome.launched
    );
    assert!(outcome.launched);
    assert_eq!(class, "game");
    assert_eq!(calls[0].command_parts, vec!["launch", APP]);
    assert_eq!(
        calls[0].log_message_prefix.as_deref(),
        Some("Launching Oracle App")
    );
    // The stub saw the argv and the config folder of the context.
    let record: Value = world.rig.recorded();
    assert_eq!(record["argv"], json!(["launch", APP]));
    assert_eq!(
        record["nileConfigPath"],
        json!(world.ctx.paths.config_dir.to_string_lossy())
    );
    assert_eq!(world.rig.spawn_count(), 1);
}

/// A run nile ends with an error code answers not launched, and the TS line says why.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_run_answers_not_launched() {
    let world = world();
    let script = scripted(world.rig.tmp.path(), "launch-fails", "", "boom\n", 3);
    let request = world.request(&script);
    let steps = world.steps(&request);

    let outcome = nile_launch(&world.ctx, &steps, request).await;

    assert!(!outcome.launched);
    assert!(outcome.rotated, "the run took the rotation");
    assert_eq!(world.spy.calls.lock().unwrap().len(), 1);
    assert_eq!(world.rig.spawn_count(), 1);
}

/// 91.1 review WR-01: in a Flatpak a game with no stored setting launches with GameMode on, the factory default there.
#[test]
fn a_flatpak_launch_reads_the_gamemode_default_as_on() {
    use gamelib_nile::launch::LaunchSteps;

    let rig = Rig::on_host_platform();
    let ctx = rig.ctx.clone();
    let game_mode = |ctx: gamelib_nile::ctx::NileCtx| {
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
