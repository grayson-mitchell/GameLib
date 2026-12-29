//! The runner log sink (quick 261229-c3i): what `logs/runners/legendary.log` and `nile.log` get from a run. Only the
//! run's own lines (its command line, the game log's name, how it ended), never a byte the store CLI printed. Every
//! secret here is a planted, made-up literal.
//!
//! The runs go through `call_runner` with the sink wrapped as the store crates' production seam wraps it, over a
//! scripted child and a fresh fake home.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{lock, runtime, Rig};
use gamelib_core::paths::{LogRunner, LogTarget};
use gamelib_core::process::{
    BoxFuture, ChunkSink, LineSink, Pipe, ProcSpec, SpecOutput, SpecRunner,
};
use gamelib_engine::ctx::Platform;
use gamelib_engine::testing::RecordingLog;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    call_runner, run_abort, ExecResult, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::runner_log;
use gamelib_launch::runner::stream::{LaunchLogSink, LogHandOff, OutputSink};
use gamelib_launch::runner::{RunnerErrors, RunnerName};
use gamelib_log::frame::FrameTarget;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};

/// Keeps every batch as it was submitted (an entry-less one too) and every general line.
#[derive(Default)]
struct Batches {
    batches: Mutex<Vec<TargetBatch>>,
    general: Mutex<Vec<String>>,
}

impl LaunchLogSink for Batches {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }
    fn submit(&self, batches: Vec<TargetBatch>) {
        lock(&self.batches).extend(batches);
    }
    fn general(&self, _prefix: Prefix, _level: Level, msg: &str) {
        lock(&self.general).push(msg.to_string());
    }
}

impl Batches {
    fn for_target(&self, target: &LogTarget) -> Vec<TargetBatch> {
        lock(&self.batches)
            .iter()
            .filter(|b| &b.target == target)
            .cloned()
            .collect()
    }

    /// The lines of one target; a raw entry is shown as `RAW:` so no assertion can miss one.
    fn lines(&self, target: &LogTarget) -> Vec<String> {
        self.for_target(target)
            .into_iter()
            .flat_map(|b| b.entries)
            .map(|entry| match entry {
                Entry::Line { msg, .. } => msg,
                Entry::Raw(text) => format!("RAW:{text}"),
            })
            .collect()
    }

    fn runner_lines(&self) -> Vec<String> {
        self.lines(&LogTarget::Runner(LogRunner::Legendary))
    }
}

/// The child: prints `chunks`, then ends as `end` says, or holds until the run is cancelled.
#[derive(Default)]
struct Child {
    chunks: Vec<(Pipe, String)>,
    end: SpecOutput,
    hold: bool,
    spawned: Mutex<usize>,
}

impl Child {
    fn exits(code: i32, chunks: &[(Pipe, &str)]) -> Arc<Child> {
        Arc::new(Child {
            chunks: chunks.iter().map(|(p, t)| (*p, t.to_string())).collect(),
            end: SpecOutput {
                code: Some(code),
                ..SpecOutput::default()
            },
            ..Child::default()
        })
    }
}

impl SpecRunner for Child {
    fn run(&self, spec: ProcSpec, _on_line: Option<LineSink>) -> BoxFuture<SpecOutput> {
        self.run_streamed(spec, Box::new(|_, _| {}))
    }

    fn run_streamed(&self, spec: ProcSpec, mut on_chunk: ChunkSink) -> BoxFuture<SpecOutput> {
        *lock(&self.spawned) += 1;
        let chunks = self.chunks.clone();
        let (end, hold) = (self.end.clone(), self.hold);
        Box::pin(async move {
            for (pipe, text) in &chunks {
                on_chunk(*pipe, text);
            }
            if hold {
                if let Some(cancel) = &spec.cancel {
                    cancel.cancelled().await;
                }
                return SpecOutput {
                    cancelled: true,
                    ..SpecOutput::default()
                };
            }
            // Long enough for an identical call to join this run.
            tokio::time::sleep(Duration::from_millis(20)).await;
            end
        })
    }
}

struct NoErrors;

impl RunnerErrors for NoErrors {
    fn handle(&self, _error: &str, _app_name: &str, _runner: RunnerName) {}
}

/// The caller's own sink: what it was given.
#[derive(Default)]
struct Caller {
    chunks: Mutex<Vec<(Pipe, String)>>,
}

impl OutputSink for Caller {
    fn chunk(&self, pipe: Pipe, text: &str) {
        lock(&self.chunks).push((pipe, text.to_string()));
    }
}

struct World {
    rig: Rig,
    ctx: Arc<LaunchCtx>,
    log: Arc<Batches>,
}

impl World {
    fn new(child: Arc<Child>) -> World {
        let rig = Rig::new();
        let log = Arc::new(Batches::default());
        let ctx = rig
            .launch_ctx(Platform::Linux, child, Arc::new(RecordingLog::default()))
            .with_log_sink(log.clone())
            .with_errors(Arc::new(NoErrors));
        World {
            ctx: Arc::new(ctx),
            rig,
            log,
        }
    }

    fn disable_logs(&self) {
        let folder = self.rig.app_folder();
        std::fs::create_dir_all(&folder).expect("the app folder");
        std::fs::write(
            folder.join("config.json"),
            r#"{"defaultSettings":{"disableLogs":true}}"#,
        )
        .expect("config.json");
    }

    fn host(&self) -> RunnerHost {
        RunnerHost {
            env: self.rig.pinned_env(),
            path: String::new(),
        }
    }

    /// One run as the store crates' seam makes it.
    async fn run(&self, args: RunnerCallArgs, caller: Arc<Caller>) -> ExecResult {
        let sink = runner_log::over(&self.ctx, &args, caller);
        call_runner(&self.ctx, args, &self.host(), sink).await
    }
}

fn args(words: &[&str]) -> RunnerCallArgs {
    RunnerCallArgs {
        stream_id: String::new(),
        command_parts: words.iter().map(|w| (*w).to_string()).collect(),
        runner: RunnerProps {
            name: RunnerName::Legendary,
            bin: "legendary".into(),
            dir: Some("/opt/store tools".into()),
            log_prefix: "Legendary".into(),
        },
        env: Default::default(),
        wrappers: Vec::new(),
        log_message_prefix: None,
        log_targets: Vec::new(),
        log_sanitizer: None,
        abort_id: Some("run".into()),
        track_key: None,
        cwd: None,
        skip_error_handler: false,
        observe: false,
        spawn_class: SpawnClassArg::Helper,
        game_program: None,
    }
}

fn game_log(kind: &str, disabled: bool) -> LogHandOff {
    LogHandOff {
        target: FrameTarget {
            kind: "game".into(),
            app_name: Some("App".into()),
            runner: Some("legendary".into()),
            log_type: Some(kind.into()),
        },
        disabled,
        rotate: true,
    }
}

const RUNNING: &str = "Running command: legendary list --json";
const ENDED: &str = "Command ended with exit code 0 \"legendary list --json\"";

#[test]
fn a_clean_run_writes_its_command_line_and_its_end_and_never_rotates() {
    runtime().block_on(async {
        let world = World::new(Child::exits(0, &[]));
        world.run(args(&["list", "--json"]), Arc::default()).await;

        assert_eq!(world.log.runner_lines(), [RUNNING, ENDED]);
        let batches = world
            .log
            .for_target(&LogTarget::Runner(LogRunner::Legendary));
        assert!(batches.iter().all(|b| !b.rotate), "{batches:?}");
        // The end is the runner log's own: `gamelib.log` keeps the lines it had.
        assert_eq!(*lock(&world.log.general), [RUNNING]);
    });
}

#[test]
fn a_failed_exit_and_a_signal_write_the_error_line() {
    runtime().block_on(async {
        for (end, want) in [
            (
                SpecOutput {
                    code: Some(3),
                    ..SpecOutput::default()
                },
                "Process exited with code 3",
            ),
            (
                SpecOutput {
                    signal: Some(9),
                    ..SpecOutput::default()
                },
                "Process terminated with signal SIGKILL",
            ),
        ] {
            let world = World::new(Arc::new(Child {
                end,
                ..Child::default()
            }));
            world.run(args(&["list", "--json"]), Arc::default()).await;

            assert_eq!(
                world.log.runner_lines(),
                [
                    RUNNING.to_string(),
                    format!("Error running command \"legendary list --json\": {want}"),
                ]
            );
        }
    });
}

#[test]
fn a_stopped_run_writes_the_abort_line() {
    runtime().block_on(async {
        let world = World::new(Arc::new(Child {
            hold: true,
            ..Child::default()
        }));
        let stop = async {
            tokio::time::sleep(Duration::from_millis(10)).await;
            assert!(run_abort(&world.ctx, "run"), "the run is registered");
        };
        let (result, ()) = tokio::join!(world.run(args(&["list", "--json"]), Arc::default()), stop);

        assert_eq!(result.abort, Some(true));
        assert_eq!(
            world.log.runner_lines(),
            [RUNNING, "Abort command \"legendary list --json\""]
        );
    });
}

/// The planted account id: 32 hex digits.
const ID: &str = "0123456789abcdef0123456789abcdef";

/// Every shape the two CLIs print, on both pipes, the last one a token cut across two reads.
fn planted_output() -> Vec<(Pipe, String)> {
    let chunks = [
        (Pipe::Stdout, "{\"account\": \"PLANTED Name\"}\n".to_string()),
        (
            Pipe::Stderr,
            format!(
                "[Core] ERROR: {{'account_id': '{ID}', 'displayName': 'PLANTED Name', 'access_token': 'PLANTED-access'}}\n"
            ),
        ),
        (
            Pipe::Stdout,
            "{\n  \"displayName\": \"PLANTED Name\"\n}\n".to_string(),
        ),
        (Pipe::Stdout, "{\"access_token\": \"PLANTED-cut".to_string()),
        (
            Pipe::Stderr,
            "[cli] INFO: Successfully logged in as \"PLANTED Name\"\n".to_string(),
        ),
        (Pipe::Stdout, "Exchange code: PLANTED\n".to_string()),
        (Pipe::Stdout, "PLANTED@example.invalid\n".to_string()),
        (
            Pipe::Stderr,
            format!("Computed save path: \"C:\\Users\\Someone\\Saved Games\\{ID}\"\n"),
        ),
        (Pipe::Stdout, "token=PLANTED-hea".to_string()),
        (Pipe::Stdout, "d-and-tail-PLANTED\n".to_string()),
    ];
    chunks.to_vec()
}

#[test]
fn nothing_the_child_prints_reaches_the_runner_log() {
    runtime().block_on(async {
        for code in [0, 1] {
            let child = Arc::new(Child {
                chunks: planted_output(),
                end: SpecOutput {
                    code: Some(code),
                    ..SpecOutput::default()
                },
                ..Child::default()
            });
            let world = World::new(child);
            let caller = Arc::new(Caller::default());
            let result = world.run(args(&["list", "--json"]), caller.clone()).await;

            let lines = world.log.runner_lines();
            assert_eq!(lines.len(), 2, "the command line and the end: {lines:?}");
            let batches = world
                .log
                .for_target(&LogTarget::Runner(LogRunner::Legendary));
            for entry in batches.iter().flat_map(|b| &b.entries) {
                assert!(!matches!(entry, Entry::Raw(_)), "a raw entry: {entry:?}");
            }
            let logged = format!("{batches:?}").to_lowercase();
            for secret in ["planted", "d-and-tail", ID, "someone", "exchange code"] {
                assert!(!logged.contains(secret), "{secret} (exit {code}): {logged}");
            }
            // The check is not empty: the caller got every chunk as it was, and a clean run's result holds it.
            assert_eq!(*lock(&caller.chunks), planted_output());
            if code == 0 {
                assert!(result.stdout.contains("PLANTED Name"), "{result:?}");
                assert!(result.stderr.contains(ID), "{result:?}");
            }
        }
    });
}

#[test]
fn a_run_with_a_game_log_names_it_and_the_game_log_keeps_the_output() {
    runtime().block_on(async {
        let world = World::new(Child::exits(0, &[(Pipe::Stdout, "verifying\n")]));
        let mut call = args(&["repair", "App"]);
        call.log_targets = vec![game_log("repair", false)];
        world.run(call, Arc::default()).await;

        assert_eq!(
            world.log.runner_lines(),
            [
                "Running command: legendary repair App",
                "Output: games/App_legendary/repair.log",
                "Command ended with exit code 0 \"legendary repair App\"",
            ]
        );
        let game = LogTarget::Game {
            app_name: "App".into(),
            runner: LogRunner::Legendary,
            kind: gamelib_core::paths::GameLogType::Repair,
        };
        assert!(
            world
                .log
                .lines(&game)
                .contains(&"RAW:verifying\n".to_string()),
            "{:?}",
            world.log.lines(&game)
        );

        // A disabled game log is written to by nobody, so no run names it.
        let world = World::new(Child::exits(0, &[]));
        let mut call = args(&["repair", "App"]);
        call.log_targets = vec![game_log("repair", true)];
        world.run(call, Arc::default()).await;
        assert!(
            !world
                .log
                .runner_lines()
                .iter()
                .any(|l| l.starts_with("Output:")),
            "{:?}",
            world.log.runner_lines()
        );
    });
}

#[cfg(unix)]
#[test]
fn a_game_run_writes_its_launch_form_and_its_end() {
    runtime().block_on(async {
        let world = World::new(Child::exits(0, &[]));
        let caller = Arc::new(Caller::default());
        let mut call = args(&["-c", "echo PLANTED-game-output"]);
        call.runner.bin = "/bin/sh".into();
        call.runner.dir = None;
        call.spawn_class = SpawnClassArg::Game;
        call.observe = true;
        let result = world.run(call, caller.clone()).await;

        assert_eq!(result.error, None, "{result:?}");
        assert!(result.stdout.contains("PLANTED-game-output"), "{result:?}");
        assert_eq!(
            world.log.runner_lines(),
            [
                "Running command: sh args=<redacted 2>",
                "Command ended with exit code 0 \"sh args=<redacted 2>\"",
            ]
        );
    });
}

#[test]
fn two_identical_runs_that_join_one_spawn_write_two_command_lines_and_one_end() {
    runtime().block_on(async {
        let child = Child::exits(0, &[]);
        let world = World::new(child.clone());
        tokio::join!(
            world.run(args(&["list", "--json"]), Arc::default()),
            world.run(args(&["list", "--json"]), Arc::default()),
        );

        assert_eq!(*lock(&child.spawned), 1);
        let lines = world.log.runner_lines();
        assert_eq!(
            lines.iter().filter(|l| *l == RUNNING).count(),
            2,
            "{lines:?}"
        );
        assert_eq!(lines.iter().filter(|l| *l == ENDED).count(), 1, "{lines:?}");
        assert_eq!(lines.len(), 3, "{lines:?}");
    });
}

#[test]
fn disabled_logs_write_nothing_and_the_caller_still_gets_every_chunk() {
    runtime().block_on(async {
        let world = World::new(Child::exits(1, &[(Pipe::Stdout, "out\n")]));
        world.disable_logs();
        let caller = Arc::new(Caller::default());
        world.run(args(&["list", "--json"]), caller.clone()).await;

        assert!(world.log.runner_lines().is_empty());
        assert_eq!(*lock(&caller.chunks), [(Pipe::Stdout, "out\n".to_string())]);
    });
}

#[test]
fn the_rotation_claim_is_one_entry_less_batch_and_nothing_with_logs_disabled() {
    let world = World::new(Child::exits(0, &[]));
    runner_log::claim_rotation(&world.ctx, LogRunner::Nile);
    assert_eq!(
        *lock(&world.log.batches),
        [TargetBatch {
            target: LogTarget::Runner(LogRunner::Nile),
            rotate: true,
            entries: Vec::new(),
        }]
    );

    let world = World::new(Child::exits(0, &[]));
    world.disable_logs();
    runner_log::claim_rotation(&world.ctx, LogRunner::Nile);
    assert!(lock(&world.log.batches).is_empty());
}
