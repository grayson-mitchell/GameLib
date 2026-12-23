//! The install raise (debug `gamelib-window-stays-in-front`): a runner (Epic, GOG, Amazon) launch on macOS never
//! called the Wine window raiser, so the game's window opened behind GameLib. `raise_game_window_for_install` finds the
//! game's processes by the install folder on their command line, waits for the first, then raises with a fresh
//! listing on every attempt.
//!
//! The spawn seam is scripted (`ps` answers one listing per call, the last repeating; `osascript` answers one line per
//! call, then `none`) and the clock is tokio's paused one, advanced a quarter of a second at a time, so the 1.5 s and
//! 2.5 s waits are exact and nothing sleeps. The one case that matters most is the Unreal stub: the exe a runner
//! declares (`CaravanSandWitch.exe`) has no window, its `-Win64-Shipping.exe` child does, and the child shows up
//! after the stub.
//!
//! POSIX only. The install raise is a macOS behaviour (`osascript`); the scripted `ps` listings and install folders
//! are POSIX, so a Windows host does not run it (90.2-38, CI).
#![cfg(unix)]

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{lock, RecordingLogSink, Rig};
use gamelib_core::process::{BoxFuture, ChunkSink, LineSink, ProcSpec, SpecOutput, SpecRunner};
use gamelib_engine::ctx::Platform;
use gamelib_engine::testing::RecordingLog;
use gamelib_knownfix::types::Runner;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::deps::{CtxPrepareDeps, DeadlineRequest, PrepareDeps};
use gamelib_launch::raise::{
    raise_game_window_for_install, start_install_raise, InstallRaiseArgs, MAX_ATTEMPTS,
    RAISE_SCRIPT,
};
use gamelib_log::{Level, Prefix};
use gamelib_wine::wine_cmd::WineHost;
use tokio::time::Instant;

const STEP: Duration = Duration::from_millis(250);

/// One recorded spawn: the program, the argv and the virtual time since the test began.
#[derive(Debug, Clone)]
struct Spawn {
    program: String,
    argv: Vec<String>,
    at_ms: u64,
}

struct ScriptedProcs {
    started: Instant,
    ps: Mutex<VecDeque<String>>,
    osascript: Mutex<VecDeque<String>>,
    spawns: Mutex<Vec<Spawn>>,
}

impl ScriptedProcs {
    fn new(ps: &[&str], osascript: &[&str]) -> Arc<ScriptedProcs> {
        Arc::new(ScriptedProcs {
            started: Instant::now(),
            ps: Mutex::new(ps.iter().map(|s| (*s).to_string()).collect()),
            osascript: Mutex::new(osascript.iter().map(|s| (*s).to_string()).collect()),
            spawns: Mutex::new(Vec::new()),
        })
    }

    fn spawns_of(&self, program: &str) -> Vec<Spawn> {
        lock(&self.spawns)
            .iter()
            .filter(|s| s.program == program)
            .cloned()
            .collect()
    }
}

impl SpecRunner for ScriptedProcs {
    fn run(&self, spec: ProcSpec, _on_line: Option<LineSink>) -> BoxFuture<SpecOutput> {
        lock(&self.spawns).push(Spawn {
            program: spec.program.clone(),
            argv: spec.argv.clone(),
            at_ms: Instant::now().duration_since(self.started).as_millis() as u64,
        });
        let stdout = match spec.program.as_str() {
            "ps" => {
                let mut ps = lock(&self.ps);
                // The last listing repeats.
                if ps.len() > 1 {
                    ps.pop_front().unwrap_or_default()
                } else {
                    ps.front().cloned().unwrap_or_default()
                }
            }
            "osascript" => lock(&self.osascript)
                .pop_front()
                .unwrap_or_else(|| "none".to_string()),
            other => panic!("unscripted program {other}"),
        };
        Box::pin(async move {
            tokio::task::yield_now().await;
            SpecOutput {
                code: Some(0),
                stdout,
                ..SpecOutput::default()
            }
        })
    }

    fn run_streamed(&self, spec: ProcSpec, _on_chunk: ChunkSink) -> BoxFuture<SpecOutput> {
        self.run(spec, None)
    }
}

struct World {
    ctx: LaunchCtx,
    procs: Arc<ScriptedProcs>,
    sink: Arc<RecordingLogSink>,
    install: String,
    _rig: Rig,
}

/// A context over a fake HOME whose install folder is `<home>/Games/Caravan SandWitch`. The listings are built from
/// `ps` templates in which `{z}` is the `Z:` form of the install folder and `{y}` its `Y:` form.
fn world(platform: Platform, ps: &[&str], osascript: &[&str]) -> World {
    let rig = Rig::new();
    let install = format!("{}/Games/Caravan SandWitch", rig.root().display());
    let z = format!("Z:{}", install.replace('/', "\\"));
    let home = format!("{}/", rig.root().display());
    let y = format!(
        "Y:\\{}",
        install
            .strip_prefix(&home)
            .expect("under home")
            .replace('/', "\\")
    );
    let listings: Vec<String> = ps
        .iter()
        .map(|t| t.replace("{z}", &z).replace("{y}", &y))
        .collect();
    let listing_refs: Vec<&str> = listings.iter().map(String::as_str).collect();
    let procs = ScriptedProcs::new(&listing_refs, osascript);
    let sink = Arc::new(RecordingLogSink::default());
    let ctx = rig
        .launch_ctx(platform, procs.clone(), Arc::new(RecordingLog::new()))
        .with_log_sink(sink.clone());
    World {
        ctx,
        procs,
        sink,
        install,
        _rig: rig,
    }
}

fn args(install: &str) -> InstallRaiseArgs {
    InstallRaiseArgs {
        context: "nile:amzn1.adg.product.x".to_string(),
        install_path: install.to_string(),
    }
}

fn paused_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .expect("runtime")
}

/// Lets every task that can run at this instant run to its next wait.
async fn settle() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

/// Advances the paused clock by `ms` in quarter-second steps, letting the tasks run between steps.
async fn advance_ms(ms: u64) {
    let mut left = Duration::from_millis(ms);
    while !left.is_zero() {
        let step = left.min(STEP);
        tokio::time::advance(step).await;
        settle().await;
        left -= step;
    }
}

fn general(sink: &RecordingLogSink) -> Vec<(Level, Prefix, String)> {
    lock(&sink.general).clone()
}

#[test]
fn an_unreal_stub_is_followed_by_its_child_and_the_child_is_raised() {
    paused_runtime().block_on(async {
        // t=0 and t=1.5 s: nothing yet; t=3 s: the stub; from t=4.5 s: the stub and its child (the window owner).
        let w = world(
            Platform::Mac,
            &[
                "",
                "",
                "101 {y}\\CaravanSandWitch.exe",
                "101 {y}\\CaravanSandWitch.exe\n202 {z}\\CaravanSandWitch\\Binaries\\Win64\\CaravanSandWitch-Win64-Shipping.exe -log\n9 /usr/bin/true",
            ],
            &["none", "CaravanSandWitch-Win64-Shipping.exe pid=202"],
        );
        let ctx = w.ctx.clone();
        let install = w.install.clone();
        let done =
            tokio::spawn(async move { raise_game_window_for_install(&ctx, args(&install)).await });
        settle().await;
        advance_ms(8_000).await;
        assert!(done.is_finished(), "the raise ends after the settle re-raise");

        let osa = w.procs.spawns_of("osascript");
        assert_eq!(osa.len(), 3, "{osa:?}");
        // Attempt 1 at t=3 s sees only the stub: the count, its pid, its name.
        assert_eq!(osa[0].at_ms, 3_000);
        assert_eq!(osa[0].argv[0], "-e");
        assert_eq!(osa[0].argv[1], RAISE_SCRIPT);
        assert_eq!(osa[0].argv[2..], ["1", "101", "CaravanSandWitch.exe"]);
        // Attempt 2, 1.5 s later, lists again: the child is a target now, and the `/usr/bin/true` line (not under
        // the folder) is not.
        assert_eq!(osa[1].at_ms, 4_500);
        assert_eq!(
            osa[1].argv[2..],
            [
                "2",
                "101",
                "202",
                "CaravanSandWitch.exe",
                "CaravanSandWitch-Win64-Shipping.exe"
            ]
        );
        // The hit is followed by one settle re-raise 2.5 s later over a fresh listing.
        assert_eq!(osa[2].at_ms, 7_000);
        assert_eq!(osa[2].argv[2], "2");

        let lines = general(&w.sink);
        assert_eq!(
            lines,
            vec![(
                Level::Info,
                Prefix::Backend,
                "raiseWineGameWindow [nile:amzn1.adg.product.x]: raised (CaravanSandWitch-Win64-Shipping.exe pid=202)"
                    .to_string()
            )]
        );
    });
}

#[test]
fn twelve_misses_make_twelve_attempts_and_one_warning() {
    paused_runtime().block_on(async {
        let w = world(Platform::Mac, &["101 {z}\\Game.exe"], &[]);
        let ctx = w.ctx.clone();
        let install = w.install.clone();
        let done =
            tokio::spawn(async move { raise_game_window_for_install(&ctx, args(&install)).await });
        settle().await;
        advance_ms(30_000).await;
        assert!(done.is_finished());

        let osa = w.procs.spawns_of("osascript");
        assert_eq!(osa.len() as u32, MAX_ATTEMPTS);
        assert_eq!(osa.last().map(|s| s.at_ms), Some(11 * 1_500));
        let lines = general(&w.sink);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].0, Level::Warning);
        assert_eq!(lines[0].1, Prefix::Backend);
        assert_eq!(
            lines[0].2,
            "raiseWineGameWindow [nile:amzn1.adg.product.x]: no window to raise after 12 attempts (pids=101 names=Game.exe)"
        );
    });
}

#[test]
fn a_game_that_never_shows_ends_at_the_watch_cap_and_raises_nothing() {
    paused_runtime().block_on(async {
        let w = world(Platform::Mac, &["1 /sbin/launchd"], &[]);
        let ctx = w.ctx.clone();
        let install = w.install.clone();
        let done =
            tokio::spawn(async move { raise_game_window_for_install(&ctx, args(&install)).await });
        settle().await;
        advance_ms(184_000).await;
        assert!(!done.is_finished(), "still waiting inside the cap");
        advance_ms(2_000).await;
        assert!(done.is_finished(), "the wait ends at the cap");

        assert!(w.procs.spawns_of("osascript").is_empty());
        let lines = general(&w.sink);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0].0, Level::Info);
        assert!(lines[0]
            .2
            .ends_with("no game process seen under the install folder, gave up"));
    });
}

#[test]
fn the_shutdown_token_ends_the_wait_for_the_game() {
    paused_runtime().block_on(async {
        let w = world(Platform::Mac, &[""], &[]);
        let ctx = w.ctx.clone();
        let install = w.install.clone();
        let done =
            tokio::spawn(async move { raise_game_window_for_install(&ctx, args(&install)).await });
        settle().await;
        advance_ms(3_000).await;
        assert!(!done.is_finished());
        w.ctx.engine.shutdown.token().cancel();
        settle().await;
        assert!(done.is_finished(), "the token ends the raise");
        assert!(w.procs.spawns_of("osascript").is_empty());
        assert!(general(&w.sink).is_empty(), "a stop logs nothing");
    });
}

#[test]
fn it_is_a_no_op_off_macos_and_for_a_path_with_no_usable_form() {
    paused_runtime().block_on(async {
        let linux = world(Platform::Linux, &["101 {z}\\Game.exe"], &[]);
        assert!(!start_install_raise(&linux.ctx, args(&linux.install)));
        raise_game_window_for_install(&linux.ctx, args(&linux.install)).await;
        assert!(lock(&linux.procs.spawns).is_empty());

        let mac = world(Platform::Mac, &["101 {z}\\Game.exe"], &[]);
        for bad in ["", "relative/Game", "/"] {
            assert!(!start_install_raise(&mac.ctx, args(bad)), "{bad:?}");
            raise_game_window_for_install(&mac.ctx, args(bad)).await;
        }
        assert!(lock(&mac.procs.spawns).is_empty());
    });
}

#[test]
fn a_game_inside_a_bottle_is_raised_by_its_c_drive_command_line() {
    paused_runtime().block_on(async {
        let w = world(
            Platform::Mac,
            &["101 C:\\Games\\Foo\\Foo.exe\n202 C:\\Games\\Foo\\Bin\\Foo-Win64-Shipping.exe\n303 C:\\windows\\explorer.exe"],
            &["Foo-Win64-Shipping.exe pid=202"],
        );
        let install = format!("{}/Bottles/Games/drive_c/Games/Foo", w._rig.root().display());
        assert!(start_install_raise(&w.ctx, args(&install)));
        settle().await;
        advance_ms(500).await;
        let osa = w.procs.spawns_of("osascript");
        assert_eq!(osa.len(), 1, "{osa:?}");
        assert_eq!(osa[0].argv[2..5], ["2", "101", "202"]);
    });
}

#[test]
fn start_runs_the_raise_in_a_task_of_its_own() {
    paused_runtime().block_on(async {
        let w = world(Platform::Mac, &["101 {z}\\Game.exe"], &["Game.exe pid=101"]);
        assert!(start_install_raise(&w.ctx, args(&w.install)));
        settle().await;
        advance_ms(4_000).await;
        // The first attempt hit, and the settle re-raise followed 2.5 s later.
        let osa = w.procs.spawns_of("osascript");
        assert_eq!(osa.len(), 2, "{osa:?}");
        assert_eq!(osa[0].at_ms, 0);
        assert_eq!(osa[1].at_ms, 2_500);
    });
}

/// The wiring: every runner launch of a Wine title passes `arm_deadline` at the end of `prepare_wine_finish`, so the
/// raise is started there for Epic (legendary), GOG and Amazon (nile). The sideload launch starts its own raise and
/// the Steam bridge has the bottle monitor's, so neither starts a second one; a game with no install path has nothing
/// to match.
#[test]
fn the_deadline_arm_starts_the_raise_for_runner_launches_only() {
    paused_runtime().block_on(async {
        let cases = [
            (Runner::Legendary, true, true),
            (Runner::Gog, true, true),
            (Runner::Nile, true, true),
            (Runner::Sideload, true, false),
            (Runner::Steam, true, false),
            (Runner::Nile, false, false),
        ];
        for (runner, has_install_path, raises) in cases {
            let w = world(Platform::Mac, &["101 {z}\\Game.exe"], &["Game.exe pid=101"]);
            let host = WineHost::default();
            let deps = CtxPrepareDeps::new(&w.ctx, &host);
            deps.arm_deadline(DeadlineRequest {
                runner,
                app_name: "app".to_string(),
                title: "Title".to_string(),
                install_path: has_install_path.then(|| w.install.clone()),
            })
            .await
            .expect("an unarmed deadline is not an error");
            settle().await;
            advance_ms(3_000).await;
            let label = format!("{runner:?} install path {has_install_path}");
            assert_eq!(
                !w.procs.spawns_of("osascript").is_empty(),
                raises,
                "{label}"
            );
            if !raises {
                assert!(
                    lock(&w.procs.spawns).is_empty(),
                    "{label}: nothing is listed"
                );
            } else {
                // The context names the runner and the app.
                assert!(
                    general(&w.sink)
                        .iter()
                        .any(|(_, _, text)| text.starts_with(&format!(
                            "raiseWineGameWindow [{}:app]: raised",
                            runner.as_str()
                        ))),
                    "{label}: {:?}",
                    general(&w.sink)
                );
            }
        }
    });
}
