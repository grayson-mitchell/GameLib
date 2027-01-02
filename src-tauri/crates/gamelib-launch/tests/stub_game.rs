//! The game class against a stub game (88.2-10): the launch arm (the output reaches the capture file, the
//! sink and the window in order, and the call resolves only after a grandchild has ended) and the
//! parent-SIGKILL arm (a game survives the death of the process that ran the op), and (88.2-11) the
//! quit-kill arm (`launch_tracked_kill_all` ends a running game's tree and the run reads as an abort), the
//! filtered tracked kill and the abort id reaching a game.
//!
//! Runs on macOS, Linux and Windows: the stub (`gamelib-launch-stub-game`, feature `harness`) is the game,
//! and every wait polls to a deadline (no fixed sleep decides a result). Every run is on a fresh `FakeHome`,
//! never the real profile.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::process::{BoxFuture, Pipe};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::dispatch;
use gamelib_launch::funnel::playtime::iso_string;
use gamelib_launch::funnel::steps::testing::{RecordingSteps, StepCall};
use gamelib_launch::funnel::{run::run_launch, FunnelHost, LaunchParams, LaunchStatus};
use gamelib_launch::game::capture::capture_file;
use gamelib_launch::game::end::{wait_end, Ended, GameEnd};
use gamelib_launch::game::record::{read_record, record_path, LaunchRecord, RecordState};
use gamelib_launch::game::registry::{GameEntry, RunIds, TrackedRegistry};
use gamelib_launch::hooks::{
    HookError, LaunchFacts, LaunchHookArgs, LaunchHookReply, ManagerHooks,
};
#[cfg(target_os = "macos")]
use gamelib_launch::runner::call_runner::call_runner_opening_app;
#[cfg(unix)]
use gamelib_launch::runner::call_runner::take_handler_verdict;
use gamelib_launch::runner::call_runner::{
    call_runner, ExecResult, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
#[cfg(unix)]
use gamelib_launch::runner::error_handler::HandlerVerdict;
use gamelib_launch::runner::stream::{LaunchLogSink, LogHandOff, OutputSink};
use gamelib_launch::runner::{RunnerErrors, RunnerName};
use gamelib_log::frame::FrameTarget;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_proc::kill_tree::kill_game_tree;
use gamelib_proc::probe;
use gamelib_proc::{spawn_game_tracked, KillOutcome};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use tokio_util::sync::CancellationToken;

const STUB: &str = env!("CARGO_BIN_EXE_gamelib-launch-stub-game");
const POLL: Duration = Duration::from_millis(100);
const LIMIT: Duration = Duration::from_secs(15);
/// How long the real powershell.exe may take to start a program.
#[cfg(windows)]
const POWERSHELL_LIMIT: Duration = Duration::from_secs(90);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Polls `pred` every 100 ms for up to 15 s; the panic names what it was waiting for.
fn wait_until(what: &str, mut pred: impl FnMut() -> bool) {
    let deadline = Instant::now() + LIMIT;
    loop {
        if pred() {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        std::thread::sleep(POLL);
    }
}

/// The pids the stub game recorded (the leader first), once the file is published.
fn recorded_pids(file: &Path, want: usize) -> Option<Vec<u32>> {
    let text = std::fs::read_to_string(file).ok()?;
    let pids: Vec<u32> = text.lines().filter_map(|l| l.trim().parse().ok()).collect();
    (pids.len() == want).then_some(pids)
}

/// Ends the game trees it was handed when dropped, on pass or panic, so a failed run leaves no stray.
struct Strays(Vec<(u32, Option<u64>)>);

impl Strays {
    fn add(&mut self, pid: u32) {
        self.0.push((pid, probe::start_time(pid)));
    }
}

impl Drop for Strays {
    fn drop(&mut self) {
        for (pid, stamp) in &self.0 {
            if let Some(stamp) = stamp {
                let _ = kill_game_tree(*pid, *stamp, Duration::from_millis(500));
            }
        }
    }
}

fn host_platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(windows) {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

fn info_platform() -> InfoPlatform {
    if cfg!(target_os = "macos") {
        InfoPlatform::Mac
    } else if cfg!(windows) {
        InfoPlatform::Windows
    } else {
        InfoPlatform::Linux
    }
}

/// Keeps what the log sink and the output sink were given.
#[derive(Default)]
struct Recorded {
    raw: Mutex<Vec<String>>,
    /// The general (`gamelib.log`) lines.
    general: Mutex<Vec<String>>,
    chunks: Mutex<Vec<(Pipe, String)>>,
    pids: Mutex<Vec<u32>>,
    /// The structured lines the per-game log was given, each with whether its batch carried the rotation.
    lines: Mutex<Vec<(String, bool)>>,
}

impl LaunchLogSink for Recorded {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }
    fn submit(&self, batches: Vec<TargetBatch>) {
        for batch in batches {
            for entry in batch.entries {
                match entry {
                    Entry::Raw(text) => lock(&self.raw).push(text),
                    Entry::Line { msg, .. } => lock(&self.lines).push((msg, batch.rotate)),
                }
            }
        }
    }
    fn general(&self, _prefix: Prefix, _level: Level, msg: &str) {
        lock(&self.general).push(msg.to_string());
    }
}

impl OutputSink for Recorded {
    fn chunk(&self, pipe: Pipe, text: &str) {
        lock(&self.chunks).push((pipe, text.to_string()));
    }
    fn spawned(&self, pid: u32) {
        lock(&self.pids).push(pid);
    }
}

struct QuietErrors;

impl RunnerErrors for QuietErrors {
    fn handle(&self, _error: &str, _app_name: &str, _runner: RunnerName) {}
}

fn ctx_over(root: &Path, log: Arc<Recorded>) -> LaunchCtx {
    let app_folder = root.join(".config").join("GameLib");
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            host_platform(),
            EnginePaths {
                tools_path: app_folder.join("tools"),
                user_data: root.join("userdata"),
                app_folder: app_folder.clone(),
                user_home: root.to_path_buf(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        )
        .with_proc(Arc::new(gamelib_proc::SpecProcRunner)),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "0.0.0",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), app_folder.join("tools")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform(),
        InfoPaths {
            app_folder: app_folder.clone(),
            user_data: app_folder,
            temp: root.join("tmp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    LaunchCtx::new(engine, knownfix, wine, info)
        .with_log_sink(log)
        .with_errors(Arc::new(QuietErrors))
}

/// The call that launches the stub game as the game class. A sideload names no app, so the capture file is
/// named for the track key.
fn game_call(track_key: &str, stub_args: &[&str]) -> RunnerCallArgs {
    RunnerCallArgs {
        stream_id: String::new(),
        command_parts: stub_args.iter().map(|a| (*a).to_string()).collect(),
        runner: RunnerProps {
            name: RunnerName::Sideload,
            bin: STUB.to_string(),
            dir: None,
            log_prefix: "Sideload".to_string(),
        },
        env: Default::default(),
        wrappers: Vec::new(),
        log_message_prefix: None,
        log_targets: vec![LogHandOff {
            target: FrameTarget {
                kind: "runner".to_string(),
                app_name: None,
                runner: Some("sideload".to_string()),
                log_type: None,
            },
            disabled: false,
            rotate: true,
        }],
        log_sanitizer: None,
        abort_id: Some(track_key.to_string()),
        track_key: Some(track_key.to_string()),
        cwd: None,
        skip_error_handler: false,
        observe: true,
        spawn_class: SpawnClassArg::Game,
        game_program: None,
    }
}

/// The game path hands its handler the output too, and keeps the verdict under the call's abort id (92.2-28).
#[cfg(unix)]
#[tokio::test]
async fn a_failed_game_run_keeps_its_handler_verdict() {
    let home = FakeHome::new("stub-game-verdict-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let mut call = game_call("realapp", &["-c", "echo 'No saved credentials'; exit 1"]);
    call.runner.bin = "/bin/sh".to_string();
    let host = RunnerHost {
        env: BTreeMap::new(),
        path: String::new(),
    };

    let result = call_runner(&ctx, call, &host, recorded.clone()).await;

    assert_eq!(
        result.error.as_deref(),
        Some("Process exited with code 1"),
        "{result:?}"
    );
    assert_eq!(take_handler_verdict(&ctx, "realapp"), HandlerVerdict::Shown);
}

fn expected_lines(n: usize) -> String {
    (0..n).map(|i| format!("line {i}\n")).collect()
}

#[tokio::test]
async fn launch_tails_output_and_waits_for_the_grandchild() {
    let home = FakeHome::new("stub-game-launch-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let pids_file = home.root().join("pids.txt");
    let mut strays = Strays(Vec::new());

    // The game prints 20 lines and exits after 300 ms; its child lives 800 ms, so it ends 500 ms after
    // the leader.
    let pids = pids_file.to_string_lossy().into_owned();
    let call = game_call(
        "launch-tail",
        &[
            "game",
            "--pids",
            &pids,
            "--child",
            "--child-exit-ms",
            "800",
            "--lines",
            "20",
            "--exit-after-ms",
            "300",
        ],
    );
    let host = RunnerHost {
        env: BTreeMap::new(),
        path: String::new(),
    };
    let started = Instant::now();
    let result: ExecResult = call_runner(&ctx, call, &host, recorded.clone()).await;
    let elapsed = started.elapsed();

    let game = recorded_pids(&pids_file, 2).expect("the game published its pids");
    strays.add(game[0]);
    strays.add(game[1]);
    assert_eq!(result.error, None, "the call failed: {result:?}");
    assert_eq!(result.abort, None);
    assert!(
        !probe::is_alive(game[1]),
        "the call resolved while the game's child ({}) was still running",
        game[1]
    );
    assert!(
        elapsed >= Duration::from_millis(700),
        "the call resolved after {elapsed:?}, before the child's 800 ms life ended"
    );
    assert_eq!(
        *lock(&recorded.pids),
        vec![game[0]],
        "runnerSpawned names the leader"
    );

    // The capture file is gone: the run drained it to its end (the sink and the log writer below hold
    // every line, so the drain happened) and then removed it.
    let capture = capture_file(
        &home.root().join(".config").join("GameLib"),
        RunnerName::Sideload,
        "launch-tail",
    );
    assert!(
        !capture.exists(),
        "a finished game run must remove its capture file"
    );

    // The sink saw the same bytes, in order, and the window (the result) holds them.
    let streamed: String = lock(&recorded.chunks)
        .iter()
        .map(|(pipe, text)| {
            assert_eq!(*pipe, Pipe::Stdout, "a capture file has one stream");
            text.as_str()
        })
        .collect();
    assert_eq!(streamed, expected_lines(20));
    assert!(result.stdout.contains("line 0") && result.stdout.contains("line 19"));

    // The log writer got the output, in order, as raw entries (the command line is a structured one).
    let written: String = lock(&recorded.raw).iter().cloned().collect();
    assert_eq!(written, expected_lines(20));
}

/// A launcher that hands off to its game, through the real powershell.exe (quick 261231-dze, assumption A7 of phase
/// 88). The test above has no PowerShell on its `PATH`, so it takes the direct spawn. Here the call is
/// `Start-Process -Wait`: once the first program is gone and only its child lives, PowerShell is still waiting and
/// the run is still open, and the run ends when the child does.
#[cfg(windows)]
#[tokio::test]
async fn the_powershell_form_keeps_the_run_open_until_a_handed_off_child_ends() {
    let system_root = std::env::var("SystemRoot").expect("SystemRoot");
    let powershell_dir = format!("{system_root}\\System32\\WindowsPowerShell\\v1.0");
    assert!(
        Path::new(&powershell_dir).join("powershell.exe").is_file(),
        "no powershell.exe in {powershell_dir}"
    );
    let home = FakeHome::new("stub-game-handoff-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let pids_file = home.root().join("pids.txt");
    let mut strays = Strays(Vec::new());

    let pids = pids_file.to_string_lossy().into_owned();
    let call = game_call(
        "handoff",
        &[
            "game",
            "--pids",
            &pids,
            "--child",
            "--child-exit-ms",
            "4000",
            "--lines",
            "2",
            "--exit-after-ms",
            "300",
        ],
    );
    let path = format!("{powershell_dir};{system_root}\\System32");
    // powershell.exe does not start without SystemRoot and windir.
    let mut env: BTreeMap<String, String> = home
        .env()
        .into_iter()
        .map(|(key, dir)| (key.to_string(), dir.to_string_lossy().into_owned()))
        .collect();
    env.insert("PATH".to_string(), path.clone());
    env.insert("SystemRoot".to_string(), system_root.clone());
    env.insert("windir".to_string(), system_root);
    let host = RunnerHost { env, path };
    let run = {
        let (ctx, recorded) = (ctx.clone(), recorded.clone());
        tokio::spawn(async move { call_runner(&ctx, call, &host, recorded).await })
    };

    // The first PowerShell of a fresh Windows machine took longer than LIMIT to start the program (CI, 2027-01-02).
    let deadline = Instant::now() + POWERSHELL_LIMIT;
    while recorded_pids(&pids_file, 2).is_none() {
        if run.is_finished() {
            let result = finished(run).await;
            panic!("the run ended before the first program published both pids: {result:?}");
        }
        assert!(
            Instant::now() < deadline,
            "the first program did not publish both pids in {POWERSHELL_LIMIT:?}"
        );
        tokio::time::sleep(POLL).await;
    }
    let game = recorded_pids(&pids_file, 2).expect("pids");
    strays.add(game[0]);
    strays.add(game[1]);
    let powershell = lock(&recorded.pids)[0];
    strays.add(powershell);
    assert_ne!(
        powershell, game[0],
        "the runner spawned the game itself, not PowerShell"
    );

    wait_async("the first program to exit", || !probe::is_alive(game[0])).await;
    // Long enough for a PowerShell that waits for the first program only to have ended.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let (waiting, open) = (probe::is_alive(powershell), !run.is_finished());
    assert!(
        probe::is_alive(game[1]),
        "the child ended too early for this test to mean anything"
    );
    assert!(
        waiting,
        "PowerShell stopped waiting while the game's child was running"
    );
    assert!(open, "the run ended while the game's child was running");

    let result = finished(run).await;
    assert_eq!(result.error, None, "the call failed: {result:?}");
    assert_eq!(result.abort, None);
    assert!(
        result.full_command.contains("Start-Process"),
        "{}",
        result.full_command
    );
    assert!(
        !probe::is_alive(game[1]),
        "the call resolved while the game's child was still running"
    );
}

/// The todo `launch-command-log-line-carries-the-raw-home-path-and-env` (quick 261129-21r): a launch's command
/// line in `gamelib.log` (uploadable) carries no home path, no env value and no argument text. The argv is the
/// shape a Linux Proton launch really has: `getWineFlags` builds the `--wrapper` value as ONE element,
/// `"<home>/.../proton" waitforexitandrun`, which opens with a quote, so the whole-element reduction of the
/// helper form (quick 261127-u6h) does not see a path in it and the raw home path reached the log. The test must
/// not be relaxed to the helper form's text: a game-class run writes the launch form, the runner by file name,
/// `args=<redacted N>` and the env names.
#[tokio::test]
async fn a_launch_writes_no_home_path_argument_or_env_value_to_the_general_log() {
    let home = FakeHome::new("stub-game-launch-form-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let root = home.root().to_string_lossy().into_owned();
    let root_fwd = root.replace('\\', "/");
    let root_back = root.replace('/', "\\");

    let wrapper = format!(
        "\"{root_fwd}/.local/share/Steam/compatibilitytools.d/GE-Proton9/proton\" waitforexitandrun"
    );
    let prefix_dir = format!("{root_fwd}/Games/GameLib/Prefixes/default/Example");
    let mut call = game_call(
        "launch-redact",
        &[
            "exit",
            "--code",
            "3",
            "--no-wine",
            "--wrapper",
            &wrapper,
            "--wine-prefix",
            &prefix_dir,
            "--",
            "-username=operator",
        ],
    );
    call.log_message_prefix = Some("Launching Example".to_string());
    call.env.0 = vec![
        ("WINEPREFIX".to_string(), prefix_dir.clone()),
        ("LANG".to_string(), "en_NZ.UTF-8".to_string()),
    ];
    let host = RunnerHost {
        env: BTreeMap::new(),
        path: String::new(),
    };
    let result: ExecResult = call_runner(&ctx, call, &host, recorded.clone()).await;
    assert_eq!(
        result.error.as_deref(),
        Some("Process exited with code 3"),
        "the stub must end as a game-class error: {result:?}"
    );

    let general = lock(&recorded.general).clone();
    for line in &general {
        for needle in [
            root.as_str(),
            root_fwd.as_str(),
            root_back.as_str(),
            "waitforexitandrun",
            "GE-Proton9",
            "operator",
            "en_NZ",
        ] {
            assert!(
                !line.contains(needle),
                "a general (gamelib.log) line carries {needle:?}: {line:?}\nall lines: {general:#?}"
            );
        }
    }
    let stub_name = Path::new(STUB)
        .file_name()
        .expect("the stub has a file name")
        .to_string_lossy()
        .into_owned();
    let launch_form = format!("{stub_name} args=<redacted 10> (env: WINEPREFIX, LANG)");
    assert_eq!(
        general.first().map(String::as_str),
        Some(format!("Launching Example: {launch_form}").as_str()),
        "all lines: {general:#?}"
    );
    assert!(
        general.contains(&format!(
            "Error running command \"{launch_form}\": Process exited with code 3"
        )),
        "all lines: {general:#?}"
    );
}

/// The stub in its `shell` mode: a stand-in for GameLib that runs `launch_runner_call` over a context rooted
/// in `user_data`, with the fake profile applied (never a hand-rolled env literal). Its stderr goes to a file,
/// so a leftover process can never hold a pipe the test waits on.
fn shell(home: &FakeHome, user_data: &Path, call: &RunnerCallArgs) -> std::process::Child {
    let args = serde_json::json!([call_json(call), null]);
    let mut cmd = std::process::Command::new(STUB);
    cmd.arg("shell")
        .arg("--user-data")
        .arg(user_data)
        .arg("--args")
        .arg(args.to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(
            std::fs::File::create(home.root().join("shell.err")).expect("shell stderr file"),
        ));
    home.apply(&mut cmd);
    cmd.spawn().expect("spawn the stand-in shell")
}

/// What the wire carries of a game call the test built (`RunnerCallArgs` is read from the wire only).
fn call_json(call: &RunnerCallArgs) -> serde_json::Value {
    serde_json::json!({
        "streamId": call.stream_id,
        "commandParts": call.command_parts,
        "runner": {
            "name": call.runner.name.as_str(),
            "bin": call.runner.bin,
            "logPrefix": call.runner.log_prefix,
        },
        "abortId": call.abort_id,
        "trackKey": call.track_key,
        "spawnClass": "game",
    })
}

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// D-05: a crash, Force Quit or `kill -9` of GameLib leaves the game running. The shell stand-in runs the
/// real launch op, the stub game it launched keeps writing its capture file after the shell is killed
/// (SIGKILL on unix, TerminateProcess on Windows), and only then is it ended, by a stamp-checked
/// `kill_game_tree` from this process.
#[test]
fn parent_sigkill_leaves_the_game_running() {
    let home = FakeHome::new("stub-game-sigkill-");
    let user_data = home.root().join("gamelib-data");
    let pids_file = home.root().join("pids.txt");
    let mut strays = Strays(Vec::new());

    // No `--lines` and no exit: the game writes a line every 50 ms until it is ended.
    let pids = pids_file.to_string_lossy().into_owned();
    let mut call = game_call("sigkill", &["game", "--pids", &pids, "--child"]);
    call.observe = false;
    call.log_targets.clear();
    let mut shell = shell(&home, &user_data, &call);
    let shell_pid = shell.id();

    wait_until("the game to publish both pids", || {
        recorded_pids(&pids_file, 2).is_some()
    });
    let game = recorded_pids(&pids_file, 2).expect("pids");
    strays.add(game[0]);
    strays.add(game[1]);
    let stamp = probe::start_time(game[0]);
    let capture = capture_file(&user_data, RunnerName::Sideload, "sigkill");
    wait_until("the game to write its capture file", || {
        file_len(&capture) > 0
    });
    assert!(
        probe::is_alive(shell_pid),
        "the shell must still be running the op"
    );

    // The process that ran the op dies without any chance to clean up.
    shell.kill().expect("kill the shell");
    shell.wait().expect("reap the shell");
    wait_until("the shell to be gone", || !probe::is_alive(shell_pid));

    assert!(probe::is_alive(game[0]), "the game died with its parent");
    assert!(
        probe::is_alive(game[1]),
        "the game's child died with its parent"
    );
    let before = file_len(&capture);
    wait_until("the capture file to keep growing", || {
        file_len(&capture) > before
    });
    assert!(probe::is_alive(game[0]) && probe::is_alive(game[1]));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&capture)
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "the capture file must be 0600");
    }

    // Another process ends the tree, with the stamp probed at launch.
    let stamp = stamp.expect("the game's start stamp");
    assert_eq!(
        kill_game_tree(game[0], stamp, Duration::from_millis(1500)),
        KillOutcome::Killed
    );
    wait_until("the game and its child to end", || {
        !probe::is_alive(game[0]) && !probe::is_alive(game[1])
    });
    // Nothing in GameLib ran after the crash, so the file is left for a re-adoption.
    assert!(
        capture.exists(),
        "a crash must leave the capture file in place"
    );
}

/// Starts the stub game as a game-class call on its own task and waits until it is registered, its pids are
/// published and (for the capture file) it has written something. Answers the run's handle and the pids.
async fn start_game(
    ctx: &LaunchCtx,
    recorded: &Arc<Recorded>,
    home: &FakeHome,
    track_key: &str,
    strays: &mut Strays,
) -> (tokio::task::JoinHandle<ExecResult>, Vec<u32>) {
    let pids_file = home.root().join(format!("{track_key}-pids.txt"));
    let pids = pids_file.to_string_lossy().into_owned();
    let call = game_call(track_key, &["game", "--pids", &pids, "--child"]);
    let host = RunnerHost {
        env: BTreeMap::new(),
        path: String::new(),
    };
    let run = {
        let (ctx, recorded) = (ctx.clone(), recorded.clone());
        tokio::spawn(async move { call_runner(&ctx, call, &host, recorded).await })
    };
    wait_async("the game to be registered and publish both pids", || {
        ctx.registry.games_running() && recorded_pids(&pids_file, 2).is_some()
    })
    .await;
    let game = recorded_pids(&pids_file, 2).expect("pids");
    strays.add(game[0]);
    strays.add(game[1]);
    (run, game)
}

/// `wait_until` for a test that runs on a tokio runtime: it yields instead of blocking the worker.
async fn wait_async(what: &str, mut pred: impl FnMut() -> bool) {
    let deadline = Instant::now() + LIMIT;
    loop {
        if pred() {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        tokio::time::sleep(POLL).await;
    }
}

async fn finished(run: tokio::task::JoinHandle<ExecResult>) -> ExecResult {
    tokio::time::timeout(LIMIT, run)
        .await
        .expect("the run did not settle after the kill")
        .expect("the run task")
}

/// SC4, the quit-kill arm: the quit's Yes is `launch_tracked_kill_all`. It ends a running game and the
/// grandchild it started (probed from outside, never through the registry), the run settles as an abort,
/// and `launch_games_running` reads false afterwards.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quit_kill_ends_the_game_tree_and_reads_as_abort() {
    let home = FakeHome::new("stub-game-quit-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let mut strays = Strays(Vec::new());
    let (run, game) = start_game(&ctx, &recorded, &home, "quit-kill", &mut strays).await;

    assert_eq!(
        dispatch("launch_games_running", &[], &ctx).await,
        Ok(serde_json::json!(true))
    );
    // The quit dialog's list read (quick 261204-l6w): exactly the runner and the key of the one game, whole-value
    // equal, so no pid, stamp, abort id or start time crosses.
    assert_eq!(
        dispatch("launch_games_list", &[], &ctx).await,
        Ok(serde_json::json!([{ "runner": "sideload", "key": "quit-kill" }]))
    );
    assert!(probe::is_alive(game[0]) && probe::is_alive(game[1]));

    let started = Instant::now();
    let killed = dispatch("launch_tracked_kill_all", &[], &ctx).await;
    assert_eq!(killed, Ok(serde_json::json!(1)));
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the kill outlasted the child grace: {:?}",
        started.elapsed()
    );
    // The kill answers once the tree is counted gone; the processes read as exited a moment later on
    // Windows (a terminated process is signalled after its threads end), so the probe from outside
    // polls to the test's limit instead of reading once. A member that escaped the kill never dies and
    // still fails here.
    wait_async(
        "the game and its child to be gone after the quit-kill",
        || !probe::is_alive(game[0]) && !probe::is_alive(game[1]),
    )
    .await;

    let result = finished(run).await;
    assert_eq!(result.error, None, "a kill is not an error: {result:?}");
    assert_eq!(result.abort, Some(true));
    // The game is over and the tail drained: its capture file is gone.
    assert!(
        !capture_file(
            &home.root().join(".config").join("GameLib"),
            RunnerName::Sideload,
            "quit-kill"
        )
        .exists(),
        "a game ended by the quit's kill must not leave its capture file"
    );
    assert_eq!(
        dispatch("launch_games_running", &[], &ctx).await,
        Ok(serde_json::json!(false))
    );
    assert_eq!(
        dispatch("launch_games_list", &[], &ctx).await,
        Ok(serde_json::json!([]))
    );
    // Nothing is left to kill, and the registrant the kill took has been given back.
    assert_eq!(
        dispatch("launch_tracked_kill_all", &[], &ctx).await,
        Ok(serde_json::json!(0))
    );
    // `drain` answers the names still registered: the kill's registrant is not among them.
    assert!(ctx
        .engine
        .shutdown
        .drain(Duration::from_millis(50))
        .is_empty());
}

/// A run dropped by the shutdown token stops tailing and signals nothing: the game keeps running and its
/// capture file stays, for a re-adoption to find.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_game_run_dropped_by_the_shutdown_keeps_its_capture_file() {
    let home = FakeHome::new("stub-game-keep-capture-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let mut strays = Strays(Vec::new());
    let (run, game) = start_game(&ctx, &recorded, &home, "keep-capture", &mut strays).await;
    let capture = capture_file(
        &home.root().join(".config").join("GameLib"),
        RunnerName::Sideload,
        "keep-capture",
    );
    wait_async("the game to write its capture file", || {
        file_len(&capture) > 0
    })
    .await;

    ctx.engine.shutdown.token().cancel();
    let result = finished(run).await;
    assert_eq!(result.abort, Some(true), "a shutdown reads as an abort");
    assert!(
        probe::is_alive(game[0]),
        "the shutdown must leave the game running"
    );
    assert!(
        capture.exists(),
        "a run dropped by the shutdown must keep the capture file"
    );
}

/// The TS filter: a runner or key that matches nothing ends nothing and leaves the game running; the game's
/// own `{ runner, key }` ends it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_filtered_tracked_kill_ends_only_the_game_it_names() {
    let home = FakeHome::new("stub-game-filter-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let mut strays = Strays(Vec::new());
    let (run, game) = start_game(&ctx, &recorded, &home, "filter-key", &mut strays).await;

    for filter in [
        serde_json::json!({ "runner": "sideload", "key": "not-this-one" }),
        serde_json::json!({ "runner": "nile" }),
        serde_json::json!({ "key": "not-this-one" }),
    ] {
        assert_eq!(
            dispatch("launch_tracked_kill", std::slice::from_ref(&filter), &ctx).await,
            Ok(serde_json::json!(0)),
            "{filter}"
        );
    }
    assert!(
        probe::is_alive(game[0]) && probe::is_alive(game[1]),
        "a filter that matched nothing ended the game"
    );
    assert!(ctx.registry.games_running());

    let own = serde_json::json!({ "runner": "sideload", "key": "filter-key" });
    assert_eq!(
        dispatch("launch_tracked_kill", &[own], &ctx).await,
        Ok(serde_json::json!(1))
    );
    let result = finished(run).await;
    assert_eq!(result.abort, Some(true));
    wait_async("the game and its child to be gone", || {
        !probe::is_alive(game[0]) && !probe::is_alive(game[1])
    })
    .await;
}

/// The abort id reaches a game run too (`run_abort` alone finds only helper runs): the tree ends and the run
/// settles as an abort. An id nothing answers to is `false`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_abort_id_ends_a_game_run_through_its_handle() {
    let home = FakeHome::new("stub-game-abort-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let mut strays = Strays(Vec::new());
    let (run, game) = start_game(&ctx, &recorded, &home, "abort-key", &mut strays).await;

    assert_eq!(
        dispatch("launch_runner_abort", &[serde_json::json!("nobody")], &ctx).await,
        Ok(serde_json::json!(false))
    );
    assert!(probe::is_alive(game[0]));
    assert_eq!(
        dispatch(
            "launch_runner_abort",
            &[serde_json::json!("abort-key")],
            &ctx
        )
        .await,
        Ok(serde_json::json!(true))
    );
    let result = finished(run).await;
    assert_eq!(result.abort, Some(true));
    wait_async("the game and its child to be gone", || {
        !probe::is_alive(game[0]) && !probe::is_alive(game[1])
    })
    .await;
}

/// Spawns the stub with `args` as a tracked game on a fresh fake profile and registers it the way a run
/// does, answering the registry entry `wait_end` reads. The leader is put in `strays` at once, so a failing
/// arm leaves nothing behind.
fn register_stub(home: &FakeHome, args: &[&str], strays: &mut Strays) -> GameEntry {
    let mut cmd = std::process::Command::new(STUB);
    cmd.args(args);
    home.apply(&mut cmd);
    let handle = spawn_game_tracked(cmd, None).expect("spawn the stub game");
    strays.add(handle.pid);
    let registry = TrackedRegistry::new();
    let ids = RunIds {
        runner: "sideload".to_string(),
        key: "wait-end".to_string(),
        abort_id: "wait-end-abort".to_string(),
        stream_id: String::new(),
    };
    let id = registry.register_game(ids, 0, CancellationToken::new(), handle);
    registry.entry(id).expect("the entry just registered")
}

/// What `gamelib_proc::diag` was told in this test binary (the sink is set once per process, first call wins).
#[cfg(unix)]
static DIAG: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[cfg(unix)]
fn capture_diag(msg: &str) {
    lock(&DIAG).push(msg.to_string());
}

/// Whether a diagnostic line was written that names `leader`'s game tree with `outside` descendants, `ended` ended.
#[cfg(unix)]
fn diag_names_the_tree(leader: u32, outside: usize, ended: usize) -> bool {
    let want =
        format!("game tree {leader}: {outside} descendant(s) outside its group, {ended} ended");
    lock(&DIAG).contains(&want)
}

/// 98.5-27: a game whose launcher started the real game in a process group of its own (Balrum: gogdl, then GOGLauncher,
/// then a `/bin/sh` script in a group of its own, then the game). The leader is a job-control shell, so the `sleep` it
/// backgrounds sits outside the leader's group. Registered in a registry of its own as a run is, with the leader in
/// `strays` at once. Answers the entry's abort id, the leader's pid and the escaper's pid (also in `strays`).
#[cfg(unix)]
fn register_escaper_game(
    home: &FakeHome,
    registry: &TrackedRegistry,
    key: &str,
    strays: &mut Strays,
) -> (String, u32, u32) {
    let pids_file = home.root().join(format!("{key}-escaper.txt"));
    // `bash` by name: Linux's `/bin/sh` is `dash`, which turns job control off when it has no terminal.
    let mut cmd = std::process::Command::new("/bin/bash");
    cmd.arg("-c")
        .arg("set -m; /bin/sleep 60 & echo $! > \"$1\"; wait")
        .arg("sh")
        .arg(&pids_file)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    home.apply(&mut cmd);
    let handle = spawn_game_tracked(cmd, None).expect("spawn the escaper game");
    let leader = handle.pid;
    strays.add(leader);
    wait_until("the launcher to publish its escaped child", || {
        recorded_pids(&pids_file, 1).is_some()
    });
    let escaper = recorded_pids(&pids_file, 1).expect("the escaped child")[0];
    strays.add(escaper);
    assert_ne!(
        probe::pgid_of(escaper),
        probe::pgid_of(leader),
        "the premise: the child sits outside the leader's group"
    );
    let abort_id = format!("{key}-abort");
    let ids = RunIds {
        runner: "sideload".to_string(),
        key: key.to_string(),
        abort_id: abort_id.clone(),
        stream_id: String::new(),
    };
    registry.register_game(ids, 0, CancellationToken::new(), handle);
    (abort_id, leader, escaper)
}

/// A process of no game's: its own group, nothing to do with the registry.
#[cfg(unix)]
fn spawn_bystander(home: &FakeHome) -> std::process::Child {
    use std::os::unix::process::CommandExt;
    let mut cmd = std::process::Command::new("/bin/sleep");
    cmd.arg("60")
        .process_group(0)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    home.apply(&mut cmd);
    cmd.spawn().expect("spawn the bystander")
}

/// 98.5-27 (G-98.5-01, Balrum): Stop ends a game through the registry's abort, the route the shell takes. A
/// descendant of the leader that sits in a group of its own must go with it, and an unrelated process in a group
/// of its own must not.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_abort_ends_the_escaper_its_launcher_started_and_spares_a_bystander() {
    gamelib_proc::set_diag_sink(capture_diag);
    let home = FakeHome::new("stub-game-escaper-abort-");
    let mut strays = Strays(Vec::new());
    let registry = TrackedRegistry::new();
    let shutdown = Shutdown::new();
    let (abort_id, leader, escaper) =
        register_escaper_game(&home, &registry, "escaper-abort", &mut strays);
    let mut bystander = spawn_bystander(&home);
    strays.add(bystander.id());
    assert!(probe::is_alive(leader) && probe::is_alive(escaper));

    let started = Instant::now();
    assert!(registry.abort_game(&shutdown, &abort_id).await);
    let elapsed = started.elapsed();
    wait_async("the leader and its escaped child to be gone", || {
        !probe::is_alive(leader) && !probe::is_alive(escaper)
    })
    .await;
    let bystander_alive = probe::is_alive(bystander.id());
    let _ = bystander.kill();
    let _ = bystander.wait();
    eprintln!("escaper abort took {elapsed:?}");
    assert!(
        elapsed < Duration::from_secs(4),
        "the abort outlasted its bound: {elapsed:?}"
    );
    assert!(bystander_alive, "a process that is no descendant was ended");
    assert!(
        diag_names_the_tree(leader, 1, 1),
        "gamelib.log must name the count: {:?}",
        lock(&DIAG)
    );
}

/// 98.5-27: the tracked kill (`launch_tracked_kill`, what `kill_tracked` runs) ends the escaper of the game it
/// names and leaves the escaper of a second registered game alone.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_filtered_kill_ends_the_escaper_of_the_game_it_names_only() {
    gamelib_proc::set_diag_sink(capture_diag);
    let home = FakeHome::new("stub-game-escaper-filter-");
    let mut strays = Strays(Vec::new());
    let registry = TrackedRegistry::new();
    let shutdown = Shutdown::new();
    let (_, first, first_escaper) =
        register_escaper_game(&home, &registry, "escaper-first", &mut strays);
    let (_, second, second_escaper) =
        register_escaper_game(&home, &registry, "escaper-second", &mut strays);

    assert_eq!(
        registry
            .kill_tracked(&shutdown, Some("sideload"), Some("escaper-first"))
            .await,
        1
    );
    wait_async("the first game and its escaped child to be gone", || {
        !probe::is_alive(first) && !probe::is_alive(first_escaper)
    })
    .await;
    assert!(
        probe::is_alive(second) && probe::is_alive(second_escaper),
        "a filtered kill that named the first game touched the second"
    );
    assert!(diag_names_the_tree(first, 1, 1));
    assert!(!diag_names_the_tree(second, 1, 1));
}

/// 98.5-27 (D-02): the quit's kill of every run (`kill_all`) ends the escaper of each.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_kill_of_all_runs_ends_every_escaper() {
    gamelib_proc::set_diag_sink(capture_diag);
    let home = FakeHome::new("stub-game-escaper-all-");
    let mut strays = Strays(Vec::new());
    let registry = TrackedRegistry::new();
    let shutdown = Shutdown::new();
    let (_, first, first_escaper) =
        register_escaper_game(&home, &registry, "escaper-all-first", &mut strays);
    let (_, second, second_escaper) =
        register_escaper_game(&home, &registry, "escaper-all-second", &mut strays);

    let started = Instant::now();
    assert_eq!(registry.kill_all(&shutdown).await, 2);
    let elapsed = started.elapsed();
    wait_async("both games and their escaped children to be gone", || {
        [first, first_escaper, second, second_escaper]
            .iter()
            .all(|&pid| !probe::is_alive(pid))
    })
    .await;
    eprintln!("escaper kill_all took {elapsed:?}");
    assert!(
        elapsed < Duration::from_secs(4),
        "the quit's kill outlasted its bound: {elapsed:?}"
    );
    assert!(diag_names_the_tree(first, 1, 1) && diag_names_the_tree(second, 1, 1));
}

/// WR-07: a game that exits with 259 (`STILL_ACTIVE`, which is also a legal exit code) is over. On Windows
/// the liveness read took 259 for "still running" and `wait_end` never ended; there the status must read
/// 259 too. On unix the exit status is 259 truncated to 3 and the run settles regardless, so the arm only
/// discriminates on Windows.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_exit_code_of_259_ends_the_run() {
    let home = FakeHome::new("stub-game-259-");
    let mut strays = Strays(Vec::new());
    let entry = register_stub(&home, &["exit", "--code", "259"], &mut strays);
    let never = CancellationToken::new();

    let ended = tokio::time::timeout(LIMIT, wait_end(&entry, GameEnd::Close, &never))
        .await
        .expect("the run of a game that exited with 259 never ended");
    match ended {
        Ended::Finished(status) => {
            #[cfg(windows)]
            assert_eq!(status.and_then(|s| s.code()), Some(259));
            #[cfg(not(windows))]
            let _ = status;
        }
        Ended::Shutdown => panic!("nothing cancelled the run, yet it read as a shutdown"),
    }
    assert!(entry.ended.load(std::sync::atomic::Ordering::SeqCst));
}

/// WR-02: `wait_end` never blocks a tokio worker on the game handle's lock. A registry kill holds that lock
/// for its whole kill (D-27), so a shutdown that fires meanwhile must still be answered within a poll
/// period. The game's leader is gone and its child keeps the group (or Job) alive, so `wait_end` sits in the
/// group poll; a std thread holds the handle's lock for 2 s, as a kill does, and the token fires 300 ms
/// into the wait. Blocking on the lock would answer only when the holder lets go, about 2 s in.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_is_answered_while_a_kill_holds_the_handle() {
    let home = FakeHome::new("stub-game-lockheld-");
    let mut strays = Strays(Vec::new());
    let pids_file = home.root().join("lockheld-pids.txt");
    let pids = pids_file.to_string_lossy().into_owned();
    let entry = register_stub(
        &home,
        &[
            "game",
            "--pids",
            &pids,
            "--child",
            "--lines",
            "0",
            "--exit-after-ms",
            "0",
        ],
        &mut strays,
    );
    wait_async("both pids published and the leader gone", || {
        recorded_pids(&pids_file, 2).is_some() && !probe::is_alive(entry.pid)
    })
    .await;
    let game = recorded_pids(&pids_file, 2).expect("pids");
    strays.add(game[1]);

    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let holder = {
        let handle = entry.handle.clone();
        std::thread::spawn(move || {
            let guard = lock(&handle);
            held_tx.send(()).expect("report the lock held");
            std::thread::sleep(Duration::from_secs(2));
            drop(guard);
        })
    };
    held_rx
        .recv_timeout(LIMIT)
        .expect("the holder never took the lock");

    let token = CancellationToken::new();
    {
        let token = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            token.cancel();
        });
    }
    let started = Instant::now();
    let ended = wait_end(&entry, GameEnd::Close, &token).await;
    let elapsed = started.elapsed();
    assert!(
        matches!(ended, Ended::Shutdown),
        "the cancel was not answered as a shutdown: {ended:?}"
    );
    assert!(
        elapsed < Duration::from_secs(1),
        "the cancel waited for the handle's lock: {elapsed:?}"
    );

    // Tidy up: the holder lets go, the tree is ended through the handle and the leader reaped.
    holder.join().expect("the lock holder");
    let mut handle = lock(&entry.handle);
    let _ = handle.kill_tree(Duration::from_millis(500));
    let _ = handle.reap_status();
}

// ---------------------------------------------------------------------------------------------
// 88.3-05, the 88.3 stub_game row (D-04, D-16): the single-flight join through the funnel, on a real game
// ---------------------------------------------------------------------------------------------

/// The managers of a funnel test whose `launch` hook runs a real game-class `call_runner` of the stub game, with
/// the funnel's own hand-off target as the log target: the part of `game.launch` that spawns, over the real
/// spawn seam. Each launch writes the pids to a file of its own, so a count of files and lines is a count of games
/// the stub itself started, not of what the registry under test believes.
struct StubGameHooks {
    /// A context without these hooks (they would otherwise hold a reference to themselves).
    ctx: LaunchCtx,
    recorded: Arc<Recorded>,
    pids_dir: std::path::PathBuf,
    /// How long each stub game lives.
    exit_after_ms: u64,
    launches: std::sync::atomic::AtomicUsize,
    /// The game's settings the facts carry (88.3-07: an after-script path, say).
    settings: serde_json::Value,
    /// The sidecar is lost: `launch` starts the game's run in a task of its own and fails with `sidecar` once the
    /// game is registered, and the hooks that need the sidecar fail the same way (and are counted).
    sidecar_lost: bool,
    sidecar_hook_calls: std::sync::atomic::AtomicUsize,
}

impl StubGameHooks {
    fn pids_file(&self, launch: usize) -> std::path::PathBuf {
        self.pids_dir.join(format!("launch-{launch}-pids.txt"))
    }

    fn launches(&self) -> usize {
        self.launches.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn sidecar_hook_calls(&self) -> usize {
        self.sidecar_hook_calls
            .load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl ManagerHooks for StubGameHooks {
    fn game_title(
        &self,
        _runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<String, HookError>> {
        let title = app_name.to_string();
        Box::pin(async move { Ok(title) })
    }

    fn force_uninstall(
        &self,
        _runner: RunnerName,
        _app_name: &str,
    ) -> BoxFuture<Result<(), HookError>> {
        Box::pin(async { Ok(()) })
    }

    fn launch_facts(
        &self,
        _runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<LaunchFacts, HookError>> {
        let facts: LaunchFacts = serde_json::from_value(serde_json::json!({
            "gameInfo": { "title": app_name, "install": {} },
            "settings": self.settings,
            "isNative": true,
        }))
        .expect("the facts read");
        Box::pin(async move { Ok(facts) })
    }

    fn clear_presence(&self, _runner: RunnerName) -> BoxFuture<Result<(), HookError>> {
        self.sidecar_hook_calls
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let lost = self.sidecar_lost;
        Box::pin(async move {
            if lost {
                Err(HookError("sidecar"))
            } else {
                Err(HookError("unavailable"))
            }
        })
    }

    fn launch(
        &self,
        _runner: RunnerName,
        app_name: &str,
        args: LaunchHookArgs,
    ) -> BoxFuture<Result<LaunchHookReply, HookError>> {
        let launch = self
            .launches
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let pids = self.pids_file(launch).to_string_lossy().into_owned();
        let exit_after = self.exit_after_ms.to_string();
        // The key every launch site tracks its run under is the app name (`abortId` / `trackKey`).
        let mut call = game_call(
            app_name,
            &[
                "game",
                "--pids",
                &pids,
                "--lines",
                "3",
                "--exit-after-ms",
                &exit_after,
            ],
        );
        // The log target is the funnel's hand-off, as `game.launch` writes the game's output to its writer.
        call.log_targets = vec![args.log.to_runner_hand_off()];
        let (ctx, recorded) = (self.ctx.clone(), self.recorded.clone());
        let lost = self.sidecar_lost;
        let app_name = app_name.to_string();
        Box::pin(async move {
            let host = RunnerHost {
                env: BTreeMap::new(),
                path: String::new(),
            };
            if lost {
                // The game's run belongs to Rust: it goes on whatever happens to the hook's caller.
                let run_ctx = ctx.clone();
                tokio::spawn(async move { call_runner(&run_ctx, call, &host, recorded).await });
                let deadline = Instant::now() + LIMIT;
                while !ctx.registry.contains("sideload", &app_name) {
                    assert!(Instant::now() < deadline, "the game never registered");
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                return Err(HookError("sidecar"));
            }
            let result = call_runner(&ctx, call, &host, recorded).await;
            Ok(LaunchHookReply {
                launched: result.error.is_none() && result.abort.is_none(),
                rotated: false,
            })
        })
    }
}

fn funnel_params() -> LaunchParams {
    LaunchParams {
        app_name: "stubapp".to_string(),
        runner: RunnerName::Sideload,
        launch_arguments: None,
        skip_version_check: None,
        args: None,
    }
}

/// A funnel context over the real spawn seam: the stub's hooks, recording steps, no window.
fn funnel_ctx(
    home: &FakeHome,
    recorded: &Arc<Recorded>,
    exit_after_ms: u64,
) -> (LaunchCtx, Arc<StubGameHooks>) {
    let (ctx, hooks, _steps) = funnel_ctx_with(
        home,
        recorded,
        exit_after_ms,
        serde_json::json!({ "verboseLogs": true }),
        false,
    );
    (ctx, hooks)
}

/// [`funnel_ctx`] with the game's settings and whether the sidecar is lost, and the recording steps.
fn funnel_ctx_with(
    home: &FakeHome,
    recorded: &Arc<Recorded>,
    exit_after_ms: u64,
    settings: serde_json::Value,
    sidecar_lost: bool,
) -> (LaunchCtx, Arc<StubGameHooks>, Arc<RecordingSteps>) {
    let base = ctx_over(home.root(), recorded.clone());
    let hooks = Arc::new(StubGameHooks {
        ctx: base.clone(),
        recorded: recorded.clone(),
        pids_dir: home.root().to_path_buf(),
        exit_after_ms,
        launches: std::sync::atomic::AtomicUsize::new(0),
        settings,
        sidecar_lost,
        sidecar_hook_calls: std::sync::atomic::AtomicUsize::new(0),
    });
    let steps = Arc::new(RecordingSteps::new());
    let ctx = base.with_hooks(hooks.clone()).with_steps(steps.clone());
    (ctx, hooks, steps)
}

/// Where the funnel's record of `stubapp` goes.
fn stub_record_path(home: &FakeHome) -> std::path::PathBuf {
    record_path(
        &home.root().join(".config").join("GameLib"),
        RunnerName::Sideload,
        "stubapp",
    )
}

/// The record, once it can be read (it is written right after the spawn).
fn wait_for_record(path: &Path) -> LaunchRecord {
    let mut found = None;
    wait_until("the funnel's launch record", || match read_record(path) {
        Ok(record) => {
            found = Some(record);
            true
        }
        Err(_) => false,
    });
    found.expect("the record")
}

/// The one pid a launch's stub game recorded, read from its own file.
fn game_pid(hooks: &StubGameHooks, launch: usize) -> u32 {
    recorded_pids(&hooks.pids_file(launch), 1)
        .unwrap_or_else(|| panic!("launch {launch} published no single pid"))[0]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_plays_through_the_funnel_spawn_one_game() {
    let home = FakeHome::new("stub-game-funnel-");
    let recorded = Arc::new(Recorded::default());
    // Long enough that the second Play is certainly made while the first game still runs.
    let (ctx, hooks) = funnel_ctx(&home, &recorded, 2_000);
    let mut strays = Strays(Vec::new());

    let first = {
        let ctx = ctx.clone();
        tokio::spawn(async move { run_launch(&ctx, funnel_params(), &FunnelHost::default()).await })
    };
    wait_async("the first Play's game to publish its pid", || {
        recorded_pids(&hooks.pids_file(0), 1).is_some()
    })
    .await;
    strays.add(game_pid(&hooks, 0));
    let second = {
        let ctx = ctx.clone();
        tokio::spawn(async move { run_launch(&ctx, funnel_params(), &FunnelHost::default()).await })
    };

    let (first, second) = (
        tokio::time::timeout(LIMIT, first)
            .await
            .expect("the first Play settles"),
        tokio::time::timeout(LIMIT, second)
            .await
            .expect("the second Play settles"),
    );
    // Both answer the first's status, after the game exits.
    assert_eq!(first.expect("task"), Ok(LaunchStatus::Done));
    assert_eq!(second.expect("task"), Ok(LaunchStatus::Done));

    // One game: one `launch` hook, one `call_runner`, one pid file (counted from what the stub wrote, not from
    // the registry under test), one spawn the sink was told about, and no second file.
    assert_eq!(hooks.launches(), 1, "one call_runner for two Plays");
    assert!(
        !hooks.pids_file(1).exists(),
        "no second game wrote its pids"
    );
    assert_eq!(*lock(&recorded.pids), vec![game_pid(&hooks, 0)]);
    assert!(
        !probe::is_alive(game_pid(&hooks, 0)),
        "the Plays settled while the game still ran"
    );
    assert!(ctx.flights.is_empty(), "the flight is given back");

    // The WR-03 line is written once, by the joiner.
    let joined = lock(&recorded.general)
        .iter()
        .filter(|line| line.contains("already in progress; joining it (WR-03)"))
        .count();
    assert_eq!(joined, 1, "the joiner line is written once");

    // The game's capture output reached the per-game log, in order, and the log closed once.
    let written: String = lock(&recorded.raw).iter().cloned().collect();
    assert!(
        written.contains(&expected_lines(3)),
        "the game's output is in the per-game log: {written:?}"
    );
    assert_eq!(written.matches("End of log").count(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_play_after_the_first_settles_launches_again() {
    let home = FakeHome::new("stub-game-funnel-again-");
    let recorded = Arc::new(Recorded::default());
    let (ctx, hooks) = funnel_ctx(&home, &recorded, 300);
    let mut strays = Strays(Vec::new());

    let first = run_launch(&ctx, funnel_params(), &FunnelHost::default()).await;
    assert_eq!(first, Ok(LaunchStatus::Done));
    strays.add(game_pid(&hooks, 0));
    assert!(ctx.flights.is_empty());

    let second = run_launch(&ctx, funnel_params(), &FunnelHost::default()).await;
    assert_eq!(second, Ok(LaunchStatus::Done));
    strays.add(game_pid(&hooks, 1));

    assert_eq!(
        hooks.launches(),
        2,
        "a Play after the first settled is a launch of its own"
    );
    assert_ne!(
        game_pid(&hooks, 0),
        game_pid(&hooks, 1),
        "two games, two pids"
    );
    let joined = lock(&recorded.general)
        .iter()
        .filter(|line| line.contains("(WR-03)"))
        .count();
    assert_eq!(joined, 0, "nothing joined");
}

// ---------------------------------------------------------------------------------------------
// 88.3-07, the launch record (D-08)
// ---------------------------------------------------------------------------------------------

/// The tracer: a funnel launch of the stub game writes its record (0600, the stub's own pid and stamp, its
/// group) while the game runs, and the funnel's normal end removes it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_funnel_launch_writes_its_record_and_removes_it_at_the_end() {
    let home = FakeHome::new("stub-game-record-");
    let recorded = Arc::new(Recorded::default());
    let (ctx, hooks) = funnel_ctx(&home, &recorded, 1_500);
    let mut strays = Strays(Vec::new());
    let path = stub_record_path(&home);

    let run = {
        let ctx = ctx.clone();
        tokio::spawn(async move { run_launch(&ctx, funnel_params(), &FunnelHost::default()).await })
    };
    wait_async("the game to publish its pid", || {
        recorded_pids(&hooks.pids_file(0), 1).is_some()
    })
    .await;
    let pid = game_pid(&hooks, 0);
    strays.add(pid);

    // During the run: the record names the stub's own pid and start stamp, it is private, and it says running.
    let record = wait_for_record(&path);
    assert_eq!(record.pid, pid);
    assert_eq!(Some(record.stamp), probe::start_time(pid));
    assert_eq!(record.runner, "sideload");
    assert_eq!(record.app_name, "stubapp");
    assert_eq!(record.state, RecordState::Running);
    assert_eq!(record.killed_at_ms, None);
    assert!(
        record.capture_offset.is_some(),
        "the game's output goes to its log, so the record tracks the tail's offset"
    );
    assert!(record.start_playing_at_ms >= record.launch_started_at_ms);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "the record must be 0600");
        assert_eq!(Some(record.pgid), probe::pgid_of(pid), "the leader's group");
    }

    let status = tokio::time::timeout(LIMIT, run)
        .await
        .expect("the launch settles")
        .expect("task");
    assert_eq!(status, Ok(LaunchStatus::Done));
    assert!(!path.exists(), "the funnel's normal end removes the record");
    // Nothing but the capture file is left in the launches folder: no temp sibling.
    let left: Vec<String> = std::fs::read_dir(path.parent().expect("launches"))
        .expect("launches")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".json") || name.contains(".tmp-"))
        .collect();
    assert!(left.is_empty(), "left behind: {left:?}");
}

/// T-261128-vqs-02: a launch whose game log is off writes its record without an offset, so a re-adoption never
/// resumes output into a log the player turned off.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_funnel_launch_with_its_game_log_off_records_no_capture_offset() {
    let home = FakeHome::new("stub-game-record-logoff-");
    let recorded = Arc::new(Recorded::default());
    let (ctx, hooks, _steps) = funnel_ctx_with(
        &home,
        &recorded,
        1_500,
        serde_json::json!({ "verboseLogs": false }),
        false,
    );
    let mut strays = Strays(Vec::new());
    let path = stub_record_path(&home);

    let run = {
        let ctx = ctx.clone();
        tokio::spawn(async move { run_launch(&ctx, funnel_params(), &FunnelHost::default()).await })
    };
    wait_async("the game to publish its pid", || {
        recorded_pids(&hooks.pids_file(0), 1).is_some()
    })
    .await;
    strays.add(game_pid(&hooks, 0));

    let record = wait_for_record(&path);
    assert_eq!(record.state, RecordState::Running);
    assert_eq!(record.capture_offset, None);
    let status = tokio::time::timeout(LIMIT, run)
        .await
        .expect("the launch settles")
        .expect("task");
    assert_eq!(status, Ok(LaunchStatus::Done));
    assert!(!path.exists());
}

/// A game-class run that no funnel session owns writes no record.
#[tokio::test]
async fn a_game_run_with_no_session_writes_no_record() {
    let home = FakeHome::new("stub-game-norecord-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let mut strays = Strays(Vec::new());
    let pids_file = home.root().join("pids.txt");
    let pids = pids_file.to_string_lossy().into_owned();
    let call = game_call(
        "stubapp",
        &["game", "--pids", &pids, "--exit-after-ms", "200"],
    );
    let host = RunnerHost {
        env: BTreeMap::new(),
        path: String::new(),
    };
    let result = call_runner(&ctx, call, &host, recorded.clone()).await;
    strays.add(recorded_pids(&pids_file, 1).expect("the game's pid")[0]);
    assert_eq!(result.error, None);
    assert!(!stub_record_path(&home).exists());
    // No record of any name: the launches folder holds no `.json` (it may not exist at all).
    let launches = home.root().join(".config").join("GameLib").join("launches");
    let records: Vec<String> = std::fs::read_dir(&launches)
        .into_iter()
        .flatten()
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".json"))
        .collect();
    assert!(
        records.is_empty(),
        "a run with no session wrote {records:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// 88.3-07, the quit-kill (D-31) and the lost sidecar (Pitfall 1)
// ---------------------------------------------------------------------------------------------

/// The settings of a game that has an after script.
fn after_script_settings() -> serde_json::Value {
    serde_json::json!({ "verboseLogs": true, "afterLaunchScriptPath": "/after-script.sh" })
}

/// What the timestamp store holds for `stubapp` (`lastPlayed`), read from the file the store host wrote.
fn last_played(home: &FakeHome) -> Option<String> {
    let text = std::fs::read_to_string(
        home.root()
            .join("userdata")
            .join("store")
            .join("timestamp.json"),
    )
    .ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value
        .pointer("/stubapp/lastPlayed")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
}

fn ran_the_after_script(steps: &RecordingSteps) -> bool {
    steps.calls().iter().any(|call| {
        matches!(call, StepCall::RunScript { script_path } if script_path == "/after-script.sh")
    })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis() as u64
}

/// D-31: the quit's Yes ends the funnel's game. Play time is recorded at the kill from the session's own start,
/// the record says `quitKilled`, the after script is owed (it does not run) and the funnel answers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quit_kill_through_the_funnel_records_playtime_and_owes_the_after_script() {
    let home = FakeHome::new("stub-game-quitfunnel-");
    let recorded = Arc::new(Recorded::default());
    let (ctx, hooks, steps) =
        funnel_ctx_with(&home, &recorded, 60_000, after_script_settings(), false);
    let mut strays = Strays(Vec::new());
    let path = stub_record_path(&home);

    let run = {
        let ctx = ctx.clone();
        tokio::spawn(async move { run_launch(&ctx, funnel_params(), &FunnelHost::default()).await })
    };
    wait_async("the game to publish its pid", || {
        recorded_pids(&hooks.pids_file(0), 1).is_some()
    })
    .await;
    strays.add(game_pid(&hooks, 0));
    // The record carries the after script this launch owes.
    let before = wait_for_record(&path);
    assert_eq!(
        before.after_script.as_ref().map(|a| a.script_path.as_str()),
        Some("/after-script.sh")
    );

    let t0 = now_ms();
    let killed = ctx.registry.kill_all(&ctx.engine.shutdown).await;
    let t1 = now_ms();
    assert_eq!(killed, 1);

    let status = tokio::time::timeout(LIMIT, run)
        .await
        .expect("the funnel answers after the quit-kill")
        .expect("task");
    assert!(status.is_ok(), "the funnel answered: {status:?}");
    assert!(
        !probe::is_alive(game_pid(&hooks, 0)),
        "the quit ended the game"
    );

    // The record is kept, quit-killed, with the kill time, and still owes the script.
    let record = read_record(&path).expect("the record is kept for the next start");
    assert_eq!(record.state, RecordState::QuitKilled);
    let killed_at = record.killed_at_ms.expect("the kill time");
    assert!(
        (t0..=t1).contains(&killed_at),
        "killed at {killed_at}, not within {t0}..={t1}"
    );
    assert!(record.after_script.is_some());
    // Play time was recorded at the kill, from the kill's own time.
    assert_eq!(last_played(&home), Some(iso_string(killed_at)));
    // The tail ran no after script.
    assert!(
        !ran_the_after_script(&steps),
        "the after script ran at the quit"
    );
    let general = lock(&recorded.general).clone();
    assert_eq!(
        general
            .iter()
            .filter(|line| line.ends_with(
                "(stubapp) was ended by the quit; its after script is owed to the next start"
            ))
            .count(),
        1,
        "{general:?}"
    );
    assert!(ctx.flights.is_empty() && ctx.sessions.is_empty());
}

/// A launch with no after script owes nothing at the quit's kill: its record is removed at the kill, its play
/// time is recorded there, and its line makes no owed claim (quick 261128-dth).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quit_kill_through_the_funnel_of_a_game_with_no_after_script_removes_its_record() {
    let home = FakeHome::new("stub-game-quitfunnel-noscript-");
    let recorded = Arc::new(Recorded::default());
    let (ctx, hooks, steps) = funnel_ctx_with(
        &home,
        &recorded,
        60_000,
        serde_json::json!({ "verboseLogs": true }),
        false,
    );
    let mut strays = Strays(Vec::new());
    let path = stub_record_path(&home);

    let run = {
        let ctx = ctx.clone();
        tokio::spawn(async move { run_launch(&ctx, funnel_params(), &FunnelHost::default()).await })
    };
    wait_async("the game to publish its pid", || {
        recorded_pids(&hooks.pids_file(0), 1).is_some()
    })
    .await;
    strays.add(game_pid(&hooks, 0));
    // A game with no after script writes a record that owes none.
    assert!(wait_for_record(&path).after_script.is_none());

    let t0 = now_ms();
    let killed = ctx.registry.kill_all(&ctx.engine.shutdown).await;
    let t1 = now_ms();
    assert_eq!(killed, 1);

    let status = tokio::time::timeout(LIMIT, run)
        .await
        .expect("the funnel answers after the quit-kill")
        .expect("task");
    assert!(status.is_ok(), "the funnel answered: {status:?}");
    assert!(
        !probe::is_alive(game_pid(&hooks, 0)),
        "the quit ended the game"
    );

    assert!(
        !path.exists(),
        "a quit-kill that owes no after script removes the record at the kill"
    );
    let played = last_played(&home).expect("play time is recorded at the kill");
    assert!(
        iso_string(t0) <= played && played <= iso_string(t1),
        "{played} not between the two instants around the kill"
    );
    assert!(
        !ran_the_after_script(&steps),
        "the after script ran at the quit"
    );
    let general = lock(&recorded.general).clone();
    assert_eq!(
        general
            .iter()
            .filter(|line| line.ends_with("(stubapp) was ended by the quit"))
            .count(),
        1,
        "{general:?}"
    );
    assert!(
        !general
            .iter()
            .any(|line| line.contains("after script is owed")),
        "{general:?}"
    );
    assert!(ctx.flights.is_empty() && ctx.sessions.is_empty());
}

/// A manager's Stop (`launch_tracked_kill`) is not the quit: the tail runs as it does today (the after script
/// runs, the record goes).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_is_not_a_quit_kill() {
    let home = FakeHome::new("stub-game-stop-");
    let recorded = Arc::new(Recorded::default());
    let (ctx, hooks, steps) =
        funnel_ctx_with(&home, &recorded, 60_000, after_script_settings(), false);
    let mut strays = Strays(Vec::new());
    let path = stub_record_path(&home);

    let run = {
        let ctx = ctx.clone();
        tokio::spawn(async move { run_launch(&ctx, funnel_params(), &FunnelHost::default()).await })
    };
    wait_async("the game to publish its pid", || {
        recorded_pids(&hooks.pids_file(0), 1).is_some()
    })
    .await;
    strays.add(game_pid(&hooks, 0));
    wait_for_record(&path);

    let stopped = ctx
        .registry
        .kill_tracked(&ctx.engine.shutdown, Some("sideload"), Some("stubapp"))
        .await;
    assert_eq!(stopped, 1);

    let status = tokio::time::timeout(LIMIT, run)
        .await
        .expect("the launch settles")
        .expect("task");
    assert!(status.is_ok(), "the funnel answered: {status:?}");
    assert!(ran_the_after_script(&steps), "a Stop runs the after script");
    assert!(!path.exists(), "a Stop's normal end removes the record");
    assert!(
        last_played(&home).is_some(),
        "the tail recorded the play time"
    );
}

/// Pitfall 1: the sidecar goes away while the game runs. The funnel does not fail the launch: it waits for the
/// game's own run to end, then records play time, runs the after script, removes the record and answers; the
/// hooks that need the sidecar are skipped.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lost_sidecar_hands_the_game_to_the_exit_watch() {
    let home = FakeHome::new("stub-game-lostsidecar-");
    let recorded = Arc::new(Recorded::default());
    let (ctx, hooks, steps) =
        funnel_ctx_with(&home, &recorded, 1_500, after_script_settings(), true);
    let mut strays = Strays(Vec::new());
    let path = stub_record_path(&home);

    let started = Instant::now();
    let run = {
        let ctx = ctx.clone();
        tokio::spawn(async move { run_launch(&ctx, funnel_params(), &FunnelHost::default()).await })
    };
    wait_async("the game to publish its pid", || {
        recorded_pids(&hooks.pids_file(0), 1).is_some()
    })
    .await;
    strays.add(game_pid(&hooks, 0));
    wait_for_record(&path);
    // The hook has already failed with `sidecar`; the funnel is waiting on the game, not finishing.
    wait_async("the funnel to say it lost the sidecar", || {
        lock(&recorded.general)
            .iter()
            .any(|line| line.contains("Lost the sidecar"))
    })
    .await;
    assert!(!run.is_finished(), "the funnel finished while the game ran");
    assert!(path.exists(), "the record stays while the game runs");
    assert!(!ran_the_after_script(&steps));

    let status = tokio::time::timeout(LIMIT, run)
        .await
        .expect("the launch settles once the game exits")
        .expect("task");
    assert_eq!(status, Ok(LaunchStatus::Done));
    assert!(
        started.elapsed() >= Duration::from_millis(1_200),
        "settled in {:?}, before the game's 1.5 s life ended",
        started.elapsed()
    );
    assert!(!probe::is_alive(game_pid(&hooks, 0)));
    assert!(last_played(&home).is_some(), "play time was recorded");
    assert!(
        ran_the_after_script(&steps),
        "the after script ran after the game"
    );
    assert!(!path.exists(), "the record is removed after the game ended");
    assert_eq!(
        hooks.sidecar_hook_calls(),
        0,
        "a hook that needs the sidecar was called"
    );
    assert!(ctx.flights.is_empty() && ctx.sessions.is_empty());
}

// ---------------------------------------------------------------------------------------------
// 88.3-09, Force Quit survival and re-adoption (D-08, D-31)
// ---------------------------------------------------------------------------------------------

/// A context over the layout the stand-in shell's funnel mode builds (`app_folder` and `user_data` are the same
/// folder), so a record the stand-in wrote is where this context's boot scan reads.
fn ctx_in(user_data: &Path, log: Arc<Recorded>) -> LaunchCtx {
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            host_platform(),
            EnginePaths {
                app_folder: user_data.to_path_buf(),
                tools_path: user_data.join("tools"),
                user_home: user_data.join("home"),
                temp: user_data.join("temp"),
                user_data: user_data.to_path_buf(),
            },
            Shutdown::new(),
        )
        .with_proc(Arc::new(gamelib_proc::SpecProcRunner)),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "0.0.0",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), user_data.join("tools")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform(),
        InfoPaths {
            app_folder: user_data.to_path_buf(),
            user_data: user_data.to_path_buf(),
            temp: user_data.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    LaunchCtx::new(engine, knownfix, wine, info)
        .with_log_sink(log)
        .with_errors(Arc::new(QuietErrors))
}

/// The after-script of the arms below: a program that writes `marker` and nothing else. It runs with an empty
/// environment on unix (the shell builtin needs none); on Windows it gets the three variables `cmd` wants.
fn marker_script(dir: &Path, marker: &Path) -> std::path::PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join("after.sh");
        std::fs::write(&script, format!("#!/bin/sh\n: > '{}'\n", marker.display()))
            .expect("script");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("mode");
        script
    }
    #[cfg(windows)]
    {
        let script = dir.join("after.bat");
        std::fs::write(
            &script,
            format!("@echo off\r\necho done> \"{}\"\r\n", marker.display()),
        )
        .expect("script");
        script
    }
}

/// What the script's environment is: nothing on unix, the three variables a batch file needs on Windows.
fn script_host() -> RunnerHost {
    let env = if cfg!(windows) {
        ["SystemRoot", "ComSpec", "PATH"]
            .iter()
            .filter_map(|name| std::env::var(name).ok().map(|v| ((*name).to_string(), v)))
            .collect()
    } else {
        BTreeMap::new()
    };
    RunnerHost {
        env,
        path: String::new(),
    }
}

/// The stand-in shell running one funnel launch of the stub game (`shell --funnel`), with the fake profile
/// applied. Its stderr goes to a file, so a leftover process can never hold a pipe the test waits on.
fn funnel_shell(
    home: &FakeHome,
    user_data: &Path,
    game_args: &[&str],
    after_script: &Path,
) -> std::process::Child {
    let mut cmd = std::process::Command::new(STUB);
    cmd.arg("shell")
        .arg("--user-data")
        .arg(user_data)
        .arg("--funnel")
        .arg(r#"{"appName":"stubapp","runner":"sideload"}"#)
        .arg("--game")
        .arg(serde_json::json!(game_args).to_string())
        .arg("--after-script")
        .arg(after_script)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(
            std::fs::File::create(home.root().join("funnel-shell.err")).expect("stderr file"),
        ));
    home.apply(&mut cmd);
    cmd.spawn().expect("spawn the stand-in shell")
}

/// What the timestamp store holds for `stubapp` under `key` (`lastPlayed`, `totalPlayed`).
fn stored_play_time(user_data: &Path, key: &str) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(user_data.join("store").join("timestamp.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value.pointer(&format!("/stubapp/{key}")).cloned()
}

/// The tracer (88.3-09): the stand-in shell runs a funnel launch and is killed (SIGKILL; TerminateProcess on
/// Windows) while the game runs. The game lives. A context over the same folder re-adopts it from its record,
/// shows it as running, writes the re-adopted line to its log, and when the game ends records play time, runs
/// the after script and removes the record.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn force_quit_survival_then_re_adopt() {
    let home = FakeHome::new("stub-game-readopt-");
    let user_data = home.root().join("gamelib-data");
    let pids_file = home.root().join("pids.txt");
    let marker = home.root().join("after-ran.txt");
    let script = marker_script(home.root(), &marker);
    let mut strays = Strays(Vec::new());
    let path = record_path(&user_data, RunnerName::Sideload, "stubapp");

    let pids = pids_file.to_string_lossy().into_owned();
    let mut shell = funnel_shell(
        &home,
        &user_data,
        &["game", "--pids", &pids, "--exit-after-ms", "5000"],
        &script,
    );
    let record = wait_for_record(&path);
    wait_until("the game to publish its pid", || {
        recorded_pids(&pids_file, 1).is_some()
    });
    let game = recorded_pids(&pids_file, 1).expect("pids")[0];
    strays.add(game);
    assert_eq!(record.pid, game, "the record names the stub game");
    assert!(record.after_script.is_some(), "the record owes the script");
    // The game keeps writing, and the live tail keeps the record's offset current (the first advance at once).
    wait_until("the record to carry a capture offset above 0", || {
        read_record(&path).is_ok_and(|r| r.capture_offset > Some(0))
    });

    // The process that ran the funnel dies without any chance to clean up.
    shell.kill().expect("kill the stand-in shell");
    shell.wait().expect("reap the stand-in shell");
    assert!(
        probe::is_alive(game),
        "the game died with the stand-in shell"
    );
    assert!(path.exists(), "the record outlives the shell");
    // What the crashed shell had handed to the game's log: where a resumed tail must start.
    let offset = read_record(&path)
        .expect("the record")
        .capture_offset
        .expect("the record tracks an offset");
    assert!(offset > 0);
    // The capture file outlives it too: a re-adoption may resume from it.
    let capture = capture_file(&user_data, RunnerName::Sideload, "stubapp");
    assert!(capture.exists(), "the capture file outlives the shell");

    // The next start.
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_in(&user_data, recorded.clone());
    let report = gamelib_launch::game::readopt::start_with_host(&ctx, &script_host());
    assert_eq!(report.adopted, 1, "{report:?}");
    assert!(
        capture.exists(),
        "a re-adopted game that is running keeps its capture file"
    );
    assert_eq!(
        (report.removed, report.owed_scripts, report.skipped),
        (0, 0, 0)
    );
    assert!(
        ctx.registry.games_running(),
        "the adopted game counts as running"
    );
    assert!(ctx.registry.contains("sideload", "stubapp"));
    let summary = ctx.registry.games();
    assert_eq!(summary.len(), 1);
    assert_eq!(
        (summary[0].pid, summary[0].stamp),
        (game, Some(record.stamp))
    );
    // One fixed line in the game's own log, appended with no rotation: the capture is resumed.
    let lines = lock(&recorded.lines).clone();
    assert_eq!(
        lines,
        vec![(
            gamelib_launch::game::readopt::RE_ADOPTED_RESUMED_LINE.to_string(),
            false
        )]
    );
    // The observer (the renderer's output) is not fed after a re-adoption: only the log is.
    assert!(
        lock(&recorded.chunks).is_empty(),
        "the observer was fed the resumed output"
    );
    // The bytes the capture holds from the recorded offset on, as of now: the resumed log starts with them.
    let from_offset = {
        let bytes = std::fs::read(&capture).expect("the capture file");
        String::from_utf8_lossy(&bytes[offset as usize..]).into_owned()
    };
    assert!(!marker.exists(), "the after script ran at adoption");

    // The game ends by itself: play time, the after script, the record and the registry entry.
    wait_until("the game to end", || !probe::is_alive(game));
    wait_until("the session to finish", || {
        !ctx.registry.games_running() && !path.exists()
    });
    assert!(stored_play_time(&user_data, "lastPlayed").is_some());
    assert!(
        stored_play_time(&user_data, "totalPlayed").is_some_and(|v| v.is_number()),
        "totalPlayed is written"
    );
    wait_until("the after script's marker", || marker.exists());
    assert!(ctx.sessions.is_empty());
    assert!(
        !capture.exists(),
        "the proved-over game's capture file is removed"
    );
    assert!(
        lock(&recorded.lines).iter().all(|(_, rotate)| !rotate),
        "no line claimed a rotation"
    );
    // The raw entries before the end marker are the capture from the recorded offset on, drained before its
    // removal: they start with what the file held right after adoption.
    let raw = lock(&recorded.raw).clone();
    let (last, before) = raw.split_last().expect("the log ends with a marker");
    assert_eq!(last, gamelib_launch::funnel::log::END_OF_LOG);
    let resumed = before.concat();
    assert!(
        resumed.starts_with(&from_offset),
        "the resumed log does not start at the recorded offset: {resumed:?} vs {from_offset:?}"
    );
}

/// Pitfall 10: a Wine launch's loader leaves and the game lives on in the group. The stub game's leader exits
/// first while its child lives; the record keeps the child as a member; after the stand-in is killed the next
/// start adopts the game through that member's proof, and the child's exit ends the session.
///
/// Unix only. On Windows the member proof is the Game Job, and a Job's name goes with its last handle
/// (88.2-25), so once GameLib is gone and the leader has exited there is nothing left to prove a member by:
/// only a live leader is re-adopted there (88.3-03 SUMMARY, "Left open"). windows-latest proved it in run
/// 46097389463 (`adopted: 0`).
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn force_quit_of_a_wine_shaped_game_re_adopts_by_its_member() {
    let home = FakeHome::new("stub-game-readopt-wine-");
    let user_data = home.root().join("gamelib-data");
    let pids_file = home.root().join("pids.txt");
    let marker = home.root().join("after-ran.txt");
    let script = marker_script(home.root(), &marker);
    let mut strays = Strays(Vec::new());
    let path = record_path(&user_data, RunnerName::Sideload, "stubapp");

    // The leader exits after 1.5 s; its child (the part of the game that matters) lives for 6 s.
    let pids = pids_file.to_string_lossy().into_owned();
    let mut shell = funnel_shell(
        &home,
        &user_data,
        &[
            "game",
            "--pids",
            &pids,
            "--child",
            "--child-exit-ms",
            "6000",
            "--exit-after-ms",
            "1500",
        ],
        &script,
    );
    wait_until("the game to publish both pids", || {
        recorded_pids(&pids_file, 2).is_some()
    });
    let game = recorded_pids(&pids_file, 2).expect("pids");
    let (leader, child) = (game[0], game[1]);
    strays.add(leader);
    strays.add(child);
    let child_stamp = probe::start_time(child).expect("the child's stamp");
    wait_until("the leader to exit", || !probe::is_alive(leader));
    wait_until("the record to name the child as a member", || {
        read_record(&path).is_ok_and(|record| {
            record.pid == leader
                && record
                    .members
                    .iter()
                    .any(|m| m.pid == child && m.stamp == child_stamp)
        })
    });

    shell.kill().expect("kill the stand-in shell");
    shell.wait().expect("reap the stand-in shell");
    assert!(
        !probe::is_alive(leader),
        "the leader is gone: the member is the only proof"
    );
    assert!(probe::is_alive(child), "the child died with the shell");

    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_in(&user_data, recorded.clone());
    let report = gamelib_launch::game::readopt::start_with_host(&ctx, &script_host());
    assert_eq!(report.adopted, 1, "{report:?}");
    assert!(ctx.registry.games_running());
    assert_eq!(lock(&recorded.lines).len(), 1, "the re-adopted line");
    assert!(!marker.exists());

    wait_until("the child to end", || !probe::is_alive(child));
    wait_until("the session to finish", || {
        !ctx.registry.games_running() && !path.exists()
    });
    assert!(stored_play_time(&user_data, "lastPlayed").is_some());
    wait_until("the after script's marker", || marker.exists());
}

// ---------------------------------------------------------------------------------------------
// Apps macOS starts (quick 261224-eqy): the tracked program is `open`, the app is nobody's child
// ---------------------------------------------------------------------------------------------

/// A fake app bundle inside the fake home. Its program is a copy of the stub binary, never of an Apple one:
/// macOS kills a copy of an Apple binary.
#[cfg(target_os = "macos")]
struct FakeApp {
    bundle: std::path::PathBuf,
    program: std::path::PathBuf,
}

#[cfg(target_os = "macos")]
fn plant_fake_app(home: &FakeHome) -> FakeApp {
    let bundle = home.root().join("Fake.app");
    let folder = bundle.join("Contents").join("MacOS");
    std::fs::create_dir_all(&folder).expect("the fake bundle");
    let program = folder.join("Fake");
    std::fs::copy(STUB, &program).expect("copy the stub into the bundle");
    FakeApp { bundle, program }
}

/// Starts `cmd` the way macOS starts an app, as far as a kill can tell: in a process group of its own and no
/// descendant of the run.
#[cfg(target_os = "macos")]
fn start_detached(
    home: &FakeHome,
    mut cmd: std::process::Command,
    strays: &mut Strays,
) -> std::process::Child {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    home.apply(&mut cmd);
    let child = cmd.spawn().expect("spawn a detached process");
    strays.add(child.id());
    child
}

/// The fake app, running from inside its bundle when this returns.
#[cfg(target_os = "macos")]
fn start_app(home: &FakeHome, app: &FakeApp, strays: &mut Strays) -> std::process::Child {
    let mut cmd = std::process::Command::new(&app.program);
    cmd.arg("idle");
    let child = start_detached(home, cmd, strays);
    wait_until("the app to run from its bundle", || {
        probe::pids_running_inside(&app.bundle).contains(&child.id())
    });
    child
}

/// The fake app ignoring SIGTERM, so ending it takes the whole grace: a run that did not wait for it would
/// answer while it still runs. The shell sets the disposition, which `exec` keeps.
#[cfg(target_os = "macos")]
fn start_stubborn_app(home: &FakeHome, app: &FakeApp, strays: &mut Strays) -> std::process::Child {
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.arg("-c")
        .arg("trap '' TERM; exec \"$0\" idle")
        .arg(&app.program);
    let child = start_detached(home, cmd, strays);
    wait_until("the app to run from its bundle", || {
        probe::pids_running_inside(&app.bundle).contains(&child.id())
    });
    child
}

/// A game run whose program stands in for `open`: `/bin/sleep`, which stays until it is ended. Answers the run
/// and its leader's pid once it is registered.
#[cfg(target_os = "macos")]
async fn start_opener(
    ctx: &LaunchCtx,
    recorded: &Arc<Recorded>,
    track_key: &str,
    bundle: Option<std::path::PathBuf>,
    strays: &mut Strays,
) -> (tokio::task::JoinHandle<ExecResult>, u32) {
    let mut call = game_call(track_key, &["60"]);
    call.runner.bin = "/bin/sleep".to_string();
    let host = RunnerHost {
        env: BTreeMap::new(),
        path: String::new(),
    };
    let run = {
        let (ctx, recorded) = (ctx.clone(), recorded.clone());
        tokio::spawn(async move {
            match bundle {
                Some(bundle) => call_runner_opening_app(&ctx, call, &host, recorded, bundle).await,
                None => call_runner(&ctx, call, &host, recorded).await,
            }
        })
    };
    wait_async("the opener to be registered", || {
        ctx.registry.games_running()
    })
    .await;
    let leader = ctx.registry.games()[0].pid;
    strays.add(leader);
    (run, leader)
}

/// Ends and reaps a process the test itself started.
#[cfg(target_os = "macos")]
fn reap(mut child: std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// How the quit and a Stop reach the registry.
#[cfg(target_os = "macos")]
enum StopBy {
    Tracked,
    QuitAll,
}

/// The kill ends the leader and the app started after it, spares the copy that was already open and the same
/// program run from outside the bundle, and the run answers only when the app is gone.
#[cfg(target_os = "macos")]
async fn a_kill_ends_the_app_of_its_run(prefix: &str, stop: StopBy) {
    let home = FakeHome::new(prefix);
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let mut strays = Strays(Vec::new());
    let app = plant_fake_app(&home);

    let already_open = start_app(&home, &app, &mut strays);
    let (run, leader) = start_opener(
        &ctx,
        &recorded,
        "opened",
        Some(app.bundle.clone()),
        &mut strays,
    )
    .await;
    let mut outside = std::process::Command::new(STUB);
    outside.arg("idle");
    let outside = start_detached(&home, outside, &mut strays);
    let opened = start_stubborn_app(&home, &app, &mut strays);
    let (opened_pid, open_pid, outside_pid) = (opened.id(), already_open.id(), outside.id());

    let started = Instant::now();
    match stop {
        StopBy::Tracked => assert_eq!(
            ctx.registry
                .kill_tracked(&Shutdown::new(), Some("sideload"), Some("opened"))
                .await,
            1
        ),
        StopBy::QuitAll => assert_eq!(
            dispatch("launch_tracked_kill_all", &[], &ctx).await,
            Ok(serde_json::json!(1))
        ),
    }
    let result = finished(run).await;
    let opened_alive = probe::is_alive(opened_pid);
    let elapsed = started.elapsed();

    assert!(!opened_alive, "the run answered before the app was gone");
    assert!(!probe::is_alive(leader), "the leader was left running");
    assert_eq!(result.abort, Some(true), "{result:?}");
    assert_eq!(result.error, None, "a kill is not an error: {result:?}");
    assert!(
        probe::is_alive(open_pid),
        "a copy of the app that was open before the run was ended"
    );
    assert!(
        probe::is_alive(outside_pid),
        "a process from outside the bundle was ended"
    );
    // The app ignored the polite request, so the kill took the grace, and no more than it may.
    assert!(
        elapsed >= Duration::from_secs(1) && elapsed < Duration::from_secs(4),
        "the kill took {elapsed:?}"
    );
    reap(opened);
    reap(already_open);
    reap(outside);
}

#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opened_app_is_ended_by_the_tracked_kill_of_its_run() {
    a_kill_ends_the_app_of_its_run("stub-game-opened-app-", StopBy::Tracked).await;
}

#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opened_app_is_ended_by_the_kill_of_all_runs() {
    a_kill_ends_the_app_of_its_run("stub-game-opened-app-all-", StopBy::QuitAll).await;
}

/// A Stop can land while `open` is still about to start the app.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opened_app_that_appears_after_the_kill_began_is_ended_too() {
    let home = FakeHome::new("stub-game-opened-app-late-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let mut strays = Strays(Vec::new());
    let app = plant_fake_app(&home);

    // Started first: it also takes the slow first run of a fresh binary off the late one.
    let already_open = start_app(&home, &app, &mut strays);
    let (run, leader) = start_opener(
        &ctx,
        &recorded,
        "late",
        Some(app.bundle.clone()),
        &mut strays,
    )
    .await;

    let mut cmd = std::process::Command::new(&app.program);
    cmd.arg("idle");
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
    }
    home.apply(&mut cmd);
    let late = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        let child = cmd.spawn().expect("spawn the late app");
        (child, Instant::now())
    });
    let began = Instant::now();
    let killed = ctx
        .registry
        .kill_tracked(&Shutdown::new(), Some("sideload"), Some("late"))
        .await;
    let returned = Instant::now();
    let (late, appeared) = late.join().expect("the late app's thread");
    strays.add(late.id());
    let late_pid = late.id();

    assert_eq!(killed, 1);
    assert!(
        began < appeared && appeared < returned,
        "the premise: the app appeared while the kill ran"
    );
    assert!(!probe::is_alive(late_pid), "the late app was left running");
    assert!(!probe::is_alive(leader));
    assert!(probe::is_alive(already_open.id()));
    assert_eq!(finished(run).await.abort, Some(true));
    reap(late);
    reap(already_open);
}

#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_run_without_an_opened_app_leaves_a_process_in_the_bundle_alone() {
    let home = FakeHome::new("stub-game-no-opened-app-");
    let recorded = Arc::new(Recorded::default());
    let ctx = ctx_over(home.root(), recorded.clone());
    let mut strays = Strays(Vec::new());
    let app = plant_fake_app(&home);

    let (run, leader) = start_opener(&ctx, &recorded, "plain", None, &mut strays).await;
    let child = start_app(&home, &app, &mut strays);

    assert_eq!(
        ctx.registry
            .kill_tracked(&Shutdown::new(), Some("sideload"), Some("plain"))
            .await,
        1
    );
    assert_eq!(finished(run).await.abort, Some(true));
    assert!(!probe::is_alive(leader));
    assert!(
        probe::is_alive(child.id()),
        "a run with no app ended a process in the bundle"
    );
    reap(child);
}
