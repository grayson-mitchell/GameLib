//! The Rust replay of `golden/move` (91-09 recorded 18 cases from the real `LegendaryGame.moveInstall` over
//! `moveOnUnix` and `moveOnWindows`, a scripted `runner.run` for the rsync probe, a scripted `spawnAsync` for rsync, mv,
//! rm and robocopy, and the scripted legendary runner for `changeGameInstallPath`'s `move --skip-move`, D-13).
//!
//! A case names a seed, `golden/move/seed/<seed>/`, a synthetic config tree. The replay copies it under a disposable
//! profile and builds a context over it with a `ScriptedRunner` (legendary) and a `ScriptedMover` (the mover's seam:
//! it spawns and deletes nothing, answers the probe and each spawn from the case's `input`, and records every call),
//! a recording renderer emitter and a recording log sink. It then runs the one call the golden lists through
//! `dispatch_sync` and compares what the TS recorded: the result, the legendary runner calls, the probe and spawn calls,
//! the renderer's `progressUpdate` messages, the log lines and the in-memory library state.
//!
//! `golden/move/deltas.json` names the differences:
//! - `move-old-folder-delete-through-safety` (D-30): each TS `rm -rf <old>` is two recorded calls here, the safety check
//!   and then the safety removal of the same request; a TS `rm` that failed (and was ignored) is a removal that failed,
//!   which Rust logs as one fixed warning;
//! - `move-logs-name-no-path`: a log line names `<path>` where the TS named a folder (Prohibition 1);
//! - `move-start-failure-text`: where the TS logged the JS error of a probe that could not start, Rust logs a fixed
//!   text;
//! - `move-folder-without-a-name-is-no-install-path`: an install path with no folder name answers the TS "No install
//!   path found" instead of moving a filesystem root;
//! - `move-windows-robocopy-exit-code-is-read-by-its-bits` (D-48 D): the TS read robocopy's code inverted and answered
//!   done whatever it was; Rust reads it by its bits (below 8 done, 8 and up an error with the new path unrecorded),
//!   and the replay rewrites the code-0 case's log and the code-8 case's answer ([`robocopy_deltas`]);
//! - `move-windows-robocopy-copies-without-purging` (D-48 D): the TS passed `/MIR`, which purges the destination; Rust
//!   passes `/E`, and the replay rewrites that one argument of every robocopy case;
//! - `move-windows-robocopy-copies-then-deletes-through-safety` (WR-02): the TS passed `/MOVE`, which deletes each
//!   source file as it is copied and bypasses the D-30 guard; Rust copies, and after an exit below 8 removes the old
//!   folder through gamelib-safety. The replay drops the move flag from each robocopy case's argv and adds the safety
//!   check and removal after a good exit (the move back of a failed record too);
//! - `move-windows-destination-is-win32` (G-91-1 G2): the six `windows` cases were recorded on a POSIX host, so their
//!   destination and the folder `move --skip-move` is given are posix; Rust builds them for the target platform, and
//!   the replay compares the win32 form ([`win32_rewrite`]).
//!
//! - `legendary-move-logs-under-legendary` (D-48 D): the first line `Moving <title> to <path>` is logged under the
//!   Legendary prefix where the TS (copied from GOG) used the GOG prefix; the replay maps that one prefix;
//! - `legendary-move-undoes-when-the-record-fails` (D-48 D): where `legendary move --skip-move` failed the TS answered done
//!   with the record on the new folder; Rust moves the files back, restores the record and answers an error
//!   ([`skip_move_deltas`], [`undo_of`]);
//! - `legendary-move-delete-sees-every-store` (D-48 D): the op takes every store's installs for the old folder's
//!   delete; the replay sends none, and two tests check the list reaches the safety request.
//!
//! Each comparison is proved able to fail by editing a copy of a case (82 D-05).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::RecordingEmitter;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::move_install::scripted::{
    MoveCall, ScriptedMover, ScriptedRemoval, ScriptedRun,
};
#[cfg(unix)]
use gamelib_launch::move_install::LaunchMover;
use gamelib_launch::move_install::{scrub_paths, Outcome, Reason, Tri};
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::dispatch_sync;
use gamelib_legendary::testing::{
    golden_dir, manifest_of, state_snapshot, Chunk, Fragmentation, Pipe as TranscriptPipe,
    RunnerScriptStep, ScriptedRunner, Transcript,
};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::{self, Json, Obj};
use gamelib_testutil::{copy_tree, FakeHome};
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const SLICE: &str = "move";
/// The cases the committed `MANIFEST.json` counts.
const MOVE_FLOOR: usize = 18;
const APP: &str = "a65a0afe57db4cd1ae1d3f38e5c536a2";
const TRACER: &str = "move--mac--gnu-rsync-moves-and-removes-the-old-folder";
const OP: &str = "legendary_move_install";

// ---------------------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<(Level, Prefix, String)>>,
}

impl LaunchLogSink for Recorder {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }
    fn submit(&self, _batches: Vec<TargetBatch>) {}
    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.lines
            .lock()
            .unwrap()
            .push((level, prefix, msg.to_string()));
    }
}

fn launch_ctx(
    root: &Path,
    windows: bool,
    recorder: Arc<Recorder>,
    emitter: Arc<RecordingEmitter>,
) -> Arc<LaunchCtx> {
    let (engine_platform, info_platform) = if windows {
        (EnginePlatform::Windows, InfoPlatform::Windows)
    } else {
        (EnginePlatform::Mac, InfoPlatform::Mac)
    };
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            engine_platform,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.join("userData"),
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
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder))
}

struct Rig {
    _home: FakeHome,
    root: PathBuf,
    ctx: LegendaryCtx,
    recorder: Arc<Recorder>,
    runner: Arc<ScriptedRunner>,
    mover: Arc<ScriptedMover>,
    emitter: Arc<RecordingEmitter>,
}

impl Rig {
    /// A golden placeholder as a real path text.
    fn expand(&self, text: &str) -> String {
        text.replace("<HOME>", &self.root.join("home").to_string_lossy())
    }
}

/// The transcript the legendary runner's `move` step answers with: a committed case, or one the oracle built.
fn step_of(step: &Value) -> RunnerScriptStep {
    let subcommand = step["subcommand"].as_str().expect("a step's subcommand");
    let base = match &step["transcript"] {
        Value::String(name) => RunnerScriptStep::for_subcommand(subcommand, name),
        Value::Object(inline) => {
            let chunks = inline["chunks"]
                .as_array()
                .expect("an inline transcript's chunks")
                .iter()
                .map(|c| Chunk {
                    pipe: match c["pipe"].as_str() {
                        Some("stdout") => TranscriptPipe::Stdout,
                        _ => TranscriptPipe::Stderr,
                    },
                    text: c["text"].as_str().unwrap_or("").to_string(),
                })
                .collect();
            RunnerScriptStep::for_subcommand(subcommand, "inline").with_inline(Transcript {
                case_id: inline["caseId"].as_str().unwrap_or("inline").to_string(),
                chunks,
                meta: json!({ "source": inline["source"], "exit": inline["exit"] }),
            })
        }
        other => panic!("a transcript of {other}"),
    };
    base.fragmented(Fragmentation::Recorded)
}

fn exit_code(value: &Value) -> Option<i32> {
    value.as_i64().map(|c| c as i32)
}

/// One scripted `rsync --version`: no `result` is a probe that throws.
fn probe_run(step: &Value) -> ScriptedRun {
    let result = &step["result"];
    if result.is_null() {
        return ScriptedRun::not_started();
    }
    let mut run = ScriptedRun::exiting(exit_code(&result["code"]));
    if let Some(stdout) = result["stdout"].as_str() {
        run = run.with_chunks(vec![(Pipe::Stdout, stdout.to_string())]);
    }
    if let Some(stderr) = result["stderr"].as_str() {
        run = run.with_stderr(stderr);
    }
    if result["timedOut"] == true {
        run = run.timing_out();
    }
    run
}

/// One scripted spawn: a recorded transcript (chunks and an exit) or a plain result.
fn spawn_run(step: &Value) -> ScriptedRun {
    if let Some(transcript) = step["transcript"].as_object() {
        let chunks = transcript["chunks"]
            .as_array()
            .expect("a transcript's chunks")
            .iter()
            .map(|c| {
                (
                    match c["pipe"].as_str() {
                        Some("stdout") => Pipe::Stdout,
                        _ => Pipe::Stderr,
                    },
                    c["text"].as_str().unwrap_or("").to_string(),
                )
            })
            .collect();
        return ScriptedRun::exiting(exit_code(&transcript["exit"]["code"])).with_chunks(chunks);
    }
    let result = &step["result"];
    ScriptedRun::exiting(exit_code(&result["code"]))
        .with_stderr(result["stderr"].as_str().unwrap_or(""))
}

/// What the TS rig was given, as the mover's script: the probe, each spawn, and the removal the TS `rm -rf` becomes.
/// Whether the case's legendary `move --skip-move` fails after the files moved: Rust then moves them back
/// (`legendary-move-undoes-when-the-record-fails`), which the mover must be scripted for.
fn skip_move_fails(input: &Value) -> bool {
    input["runnerScript"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|step| {
            step["subcommand"] == "move"
                && step["transcript"]["exit"]["code"]
                    .as_i64()
                    .is_some_and(|code| code != 0)
        })
}

fn mover_of(input: &Value) -> ScriptedMover {
    mover_with_back(input, ScriptedRun::exiting(Some(0)))
}

/// [`mover_of`] with `back` as the run of the move back, for a case whose `--skip-move` fails.
fn mover_with_back(input: &Value, back: ScriptedRun) -> ScriptedMover {
    let mut mover = ScriptedMover::new();
    for step in input["processScript"].as_array().into_iter().flatten() {
        mover = mover.probing(probe_run(step));
    }
    let mut removal = ScriptedRemoval::default();
    for step in input["spawnScript"].as_array().into_iter().flatten() {
        if step["command"] == "rm" {
            // A `rm` that failed was ignored by the TS; the removal that failed is a warning here.
            if step["result"]["code"] != 0 {
                removal.outcome = Outcome::Failed;
            }
        } else {
            mover = mover.spawning(spawn_run(step));
        }
    }
    if skip_move_fails(input) {
        mover = with_back_move(mover, input, back);
    }
    mover.removing(removal)
}

/// The move back after a failed record: the same probe where the move used one (unix), then one run of `back`.
fn with_back_move(mut mover: ScriptedMover, input: &Value, back: ScriptedRun) -> ScriptedMover {
    if let Some(probe) = input["processScript"].as_array().and_then(|p| p.first()) {
        mover = mover.probing(probe_run(probe));
    }
    mover.spawning(back)
}

fn build_rig(top: &Value, mover: ScriptedMover) -> Rig {
    let input = &top["input"];
    let windows = top["platform"] == "windows";
    let home = FakeHome::new("legendary-move-");
    let root = home.root().to_path_buf();
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
            .to_string(),
    )
    .unwrap();

    let recorder = Arc::new(Recorder::default());
    let emitter = Arc::new(RecordingEmitter::new());
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    let script: Vec<RunnerScriptStep> = input["runnerScript"]
        .as_array()
        .into_iter()
        .flatten()
        .map(step_of)
        .collect();
    let runner = ScriptedRunner::new(
        script,
        vec![(
            paths.config_dir.to_string_lossy().into_owned(),
            "<CONFIG>".to_string(),
        )],
    );
    let mover = Arc::new(mover);
    let ctx = LegendaryCtx::new(
        launch_ctx(&root, windows, recorder.clone(), emitter.clone()),
        paths,
        if windows {
            Platform::Windows
        } else {
            Platform::Mac
        },
        false,
    )
    .with_runner(runner.clone())
    .with_mover(mover.clone());

    let seed = top["seed"].as_str().expect("seed");
    let seed_dir = golden_dir(SLICE).join("seed").join(seed);
    assert!(seed_dir.is_dir(), "no seed {seed}");
    copy_tree(&seed_dir, &ctx.paths.config_dir);
    gamelib_legendary::library::init(&ctx);
    Rig {
        _home: home,
        root,
        ctx,
        recorder,
        runner,
        mover,
        emitter,
    }
}

fn rig(top: &Value) -> Rig {
    build_rig(top, mover_of(&top["input"]))
}

fn host() -> Value {
    json!({ "env": {}, "path": "" })
}

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
    }
}

fn expand_json(rig: &Rig, value: &Json) -> Json {
    match value {
        Json::Str(text) => Json::Str(rig.expand(text)),
        Json::Arr(items) => Json::Arr(items.iter().map(|i| expand_json(rig, i)).collect()),
        Json::Obj(fields) => {
            let mut out = Obj::new();
            for (key, item) in fields.iter() {
                out.insert_js(key.clone(), expand_json(rig, item));
            }
            Json::Obj(out)
        }
        other => other.clone(),
    }
}

fn expand_runner_calls(rig: &Rig, golden: &Value) -> Value {
    let mut calls = golden.clone();
    for call in calls.as_array_mut().into_iter().flatten() {
        for part in call["commandParts"].as_array_mut().into_iter().flatten() {
            if let Some(text) = part.as_str() {
                *part = json!(rig.expand(text));
            }
        }
    }
    calls
}

/// The first string of a call label, `moveInstall("<HOME>/Moved")`.
fn arg_of(label: &str) -> Result<String, String> {
    let inner = label
        .split_once('(')
        .ok_or_else(|| format!("no arguments in {label:?}"))?
        .1;
    serde_json::Deserializer::from_str(inner)
        .into_iter::<String>()
        .next()
        .ok_or_else(|| format!("no argument in {label:?}"))?
        .map_err(|e| format!("{label:?}: {e}"))
}

// ---------------------------------------------------------------------------------------------------------
// What the TS recorded, as Rust records it (the deltas)
// ---------------------------------------------------------------------------------------------------------

/// The safety request Rust asks about the old folder (`move-old-folder-delete-through-safety`): one `game-install`
/// target; the legendary installs as the known ones, the title's own among them; the home and app folders, the
/// destination and the folder the user chose protected.
fn expected_request(rig: &Rig, old: &str, destination: &str, new_base: &str) -> Value {
    expected_request_of(rig, old, old, destination, new_base)
}

/// The safety request of a delete of `target`, when the title's own recorded install (a known install) is `known`.
fn expected_request_of(
    rig: &Rig,
    target: &str,
    known: &str,
    destination: &str,
    new_base: &str,
) -> Value {
    json!({
        "targets": [{
            "id": APP, "path": target, "kind": "game-install", "trustRoot": null, "executable": null
        }],
        "knownInstalls": [{ "key": format!("legendary:{APP}"), "path": known }],
        "selfKey": format!("legendary:{APP}"),
        "protectedRoots": [
            rig.root.join("home").to_string_lossy(),
            rig.root.to_string_lossy(),
            destination,
            new_base
        ]
    })
}

/// The calls the TS made as the mover's calls: the probe, then each spawn, with a `rm -rf` as the safety check and
/// the safety removal of the same request.
fn expected_calls(rig: &Rig, top: &Value, new_base: &str) -> Result<Vec<MoveCall>, String> {
    let mut calls = Vec::new();
    for probe in top["processCalls"].as_array().ok_or("no processCalls")? {
        calls.push(MoveCall::Probe {
            command: probe["command"]
                .as_str()
                .ok_or("a probe's command")?
                .to_string(),
            args: strings(&probe["args"], rig),
            timeout_ms: probe["timeoutMs"].as_u64().ok_or("a probe's timeout")? as u128,
        });
    }
    let spawns = top["spawnCalls"].as_array().ok_or("no spawnCalls")?;
    // The destination: the last argument of the rsync or mv run; robocopy's is its second (its last is a flag).
    let destination = spawns
        .iter()
        .find(|s| s["command"] != "rm")
        .and_then(|s| {
            let args = s["args"].as_array()?;
            if s["command"] == "robocopy" {
                args.get(1).cloned()
            } else {
                args.last().cloned()
            }
        })
        .and_then(|d| d.as_str().map(|d| rig.expand(d)))
        .unwrap_or_default();
    for spawn in spawns {
        let command = spawn["command"].as_str().ok_or("a spawn's command")?;
        let args = strings(&spawn["args"], rig);
        if command == "rm" {
            check(args.len() == 2 && args[0] == "-rf", || {
                format!("the golden's rm is {args:?}")
            })?;
            let request = expected_request(rig, &args[1], &destination, new_base);
            calls.push(MoveCall::Check(request.clone()));
            calls.push(MoveCall::Remove(request));
        } else {
            calls.push(MoveCall::Spawn {
                command: command.to_string(),
                args: args.clone(),
            });
            // WR-02: robocopy only copies; after an exit below 8 the old folder goes through gamelib-safety. The
            // request's destination is robocopy's own, in win32 form (the mover protects what it answers).
            if command == "robocopy"
                && robocopy_exit_of(top).is_some_and(|code| (0..8).contains(&code))
            {
                let old = args.first().ok_or("robocopy's source")?;
                let request = expected_request(
                    rig,
                    old,
                    &destination_text(true, new_base, folder_of(old)?),
                    new_base,
                );
                calls.push(MoveCall::Check(request.clone()));
                calls.push(MoveCall::Remove(request));
            }
        }
    }
    Ok(calls)
}

/// The exit code the golden's robocopy answers (recorded, or the synthetic case's scripted one).
fn robocopy_exit_of(top: &Value) -> Option<i64> {
    let spawn = &top["input"]["spawnScript"][0];
    if spawn["command"] != "robocopy" {
        return None;
    }
    spawn["transcript"]["exit"]["code"]
        .as_i64()
        .or_else(|| spawn["result"]["code"].as_i64())
}

fn strings(value: &Value, rig: &Rig) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| rig.expand(a.as_str().unwrap_or("")))
        .collect()
}

/// The log lines Rust writes for the golden's: the folders as `<path>` (`move-logs-name-no-path`), the probe's JS
/// error as a fixed text (`move-start-failure-text`), and, after the rsync's `Finished Moving`, the one warning of a
/// removal that failed where the TS `rm` failed and was ignored (`move-old-folder-delete-through-safety`).
fn expected_logs(
    rig: &Rig,
    top: &Value,
    new_base: &str,
) -> Result<Vec<(String, String, String)>, String> {
    let old = rig.expand(
        top["input"]["oldInstallPath"]
            .as_str()
            .ok_or("oldInstallPath")?,
    );
    let windows = top["platform"] == "windows";
    let name = folder_of(&old)?;
    // The destination as Rust's mover builds it, for the case's platform, and as the TS recorded it on its POSIX host.
    let destination = destination_text(windows, new_base, name);
    let recorded = format!("{new_base}/{name}");
    let origin = format!("{old}/");
    let paths = [
        origin.as_str(),
        old.as_str(),
        destination.as_str(),
        recorded.as_str(),
        new_base,
    ];
    let rm_failed = top["input"]["spawnScript"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|s| s["command"] == "rm" && s["result"]["code"] != 0);
    let mut out = Vec::new();
    for line in top["logs"].as_array().ok_or("no logs")? {
        let golden = rig.expand(line["text"].as_str().ok_or("a log's text")?);
        let text = if golden == "Error: spawn rsync ENOENT" {
            "Error: rsync could not be started".to_string()
        } else {
            scrub_paths(&golden, &paths)
        };
        let is_finished = text.starts_with("Finished Moving ");
        // `legendary-move-logs-under-legendary`: the TS logged `Moving <title> to <path>` under the GOG prefix.
        let prefix = match line["prefix"].as_str().unwrap_or("") {
            "Gog" if text.starts_with("Moving ") => "Legendary",
            other => other,
        };
        out.push((
            line["level"].as_str().ok_or("a log's level")?.to_string(),
            prefix.to_string(),
            text,
        ));
        if is_finished && rm_failed {
            out.push((
                "warning".to_string(),
                "Backend".to_string(),
                "Left the old install folder in place: delete-failed".to_string(),
            ));
        }
    }
    Ok(out)
}

/// The last non-empty `/` segment of a recorded (POSIX) old install path.
fn folder_of(old: &str) -> Result<&str, String> {
    old.rsplit('/')
        .find(|segment| !segment.is_empty())
        .ok_or_else(|| "an old path with no name".to_string())
}

/// A normalized path's win32 form, from its text alone. The mover builds its paths with `join_path`, so an expectation
/// built with it too could not see it go wrong (91 review IN-03).
fn win32_text(path: &str) -> String {
    path.replace('/', "\\")
}

/// The folder `name` in `base`, as the mover writes it for the case's platform.
fn destination_text(windows: bool, base: &str, name: &str) -> String {
    let posix = format!("{base}/{name}");
    if windows {
        win32_text(&posix)
    } else {
        posix
    }
}

/// What a `windows` case's replay rewrites, `move-windows-destination-is-win32`: the TS ran on Windows where Node's
/// `path` is `path.win32`, but the oracle recorded the cases on a POSIX host. Rust builds the move's paths for the
/// target platform on every host, so the expected values are the win32 form of what was recorded.
struct Win32Rewrite {
    /// The destination as recorded: `<new base>/<folder name>`.
    recorded: String,
    /// The recorded destination in win32 form: robocopy's destination and the new install path.
    destination: String,
    /// The new base in win32 form: the folder `legendary move --skip-move` is given.
    parent: String,
    /// What was rewritten, by kind: a case that rewrote none of a kind compared nothing there.
    spawn_args: usize,
    command_parts: usize,
    state_strings: usize,
}

fn win32_rewrite(rig: &Rig, top: &Value, new_base: &str) -> Result<Win32Rewrite, String> {
    let old = rig.expand(
        top["input"]["oldInstallPath"]
            .as_str()
            .ok_or("oldInstallPath")?,
    );
    let name = folder_of(&old)?;
    Ok(Win32Rewrite {
        recorded: format!("{new_base}/{name}"),
        destination: destination_text(true, new_base, name),
        parent: win32_text(new_base),
        spawn_args: 0,
        command_parts: 0,
        state_strings: 0,
    })
}

impl Win32Rewrite {
    /// Whole-string equality only, never a substring.
    fn spawns(&mut self, calls: &mut [MoveCall]) {
        for call in calls {
            if let MoveCall::Spawn { args, .. } = call {
                for arg in args {
                    if *arg == self.recorded {
                        *arg = self.destination.clone();
                        self.spawn_args += 1;
                    }
                }
            }
        }
    }

    fn runner_calls(&mut self, new_base: &str, calls: &mut Value) {
        for call in calls.as_array_mut().into_iter().flatten() {
            for part in call["commandParts"].as_array_mut().into_iter().flatten() {
                if part.as_str() == Some(new_base) {
                    *part = json!(self.parent);
                    self.command_parts += 1;
                }
            }
        }
    }

    fn state(&mut self, value: &Json) -> Json {
        match value {
            Json::Str(text) if *text == self.recorded => {
                self.state_strings += 1;
                Json::Str(self.destination.clone())
            }
            Json::Arr(items) => Json::Arr(items.iter().map(|i| self.state(i)).collect()),
            Json::Obj(fields) => {
                let mut out = Obj::new();
                for (key, item) in fields.iter() {
                    out.insert_js(key.clone(), self.state(item));
                }
                Json::Obj(out)
            }
            other => other.clone(),
        }
    }

    /// A case that moved something must have rewritten each kind, or the rewrite compared nothing.
    fn check_not_vacuous(&self, top: &Value) -> Result<(), String> {
        if top["spawnCalls"].as_array().is_some_and(Vec::is_empty) {
            return Ok(());
        }
        // A move that failed (the answer is an error) calls legendary not at all and records no new path.
        let moved = top["calls"][0]["result"]["status"] == "done";
        let mut facets = vec![("the robocopy destination argument", self.spawn_args)];
        if moved {
            facets.push(("the legendary parent folder", self.command_parts));
            facets.push(("the recorded install path", self.state_strings));
        }
        for (facet, count) in facets {
            check(count > 0, || {
                format!("the windows rewrite found no {facet}: it compared nothing")
            })?;
        }
        Ok(())
    }
}

/// The robocopy deltas (D-48 D, `golden/move/deltas.json`): a `windows` case that ran robocopy is rewritten to what Rust
/// answers, by whole values and only where the TS recorded the behaviour the delta changes, so a planted edit in the
/// rewritten part is still seen.
///
/// - `move-windows-robocopy-exit-code-is-read-by-its-bits`: the code-0 case logged an error where Rust logs
///   `Finished Moving`; the code-8 case (synthetic, no robocopy ran) answered done and recorded the new path, where Rust
///   answers `robocopy exited with code 8`, logs it twice, calls legendary not at all and leaves the library as it was.
///
/// - `move-windows-robocopy-copies-without-purging`: the recorded `/MIR` is `/E`.
/// - `move-windows-robocopy-copies-then-deletes-through-safety`: the recorded `/MOVE` is gone (the old folder's delete,
///   after a good exit, is added to the expected calls by [`expected_calls`]).
fn robocopy_deltas(golden: &Json) -> Json {
    let top = golden.to_value();
    let spawn = &top["input"]["spawnScript"][0];
    if top["platform"] != "windows" || spawn["command"] != "robocopy" {
        return golden.clone();
    }
    let code = spawn["transcript"]["exit"]["code"]
        .as_i64()
        .or_else(|| spawn["result"]["code"].as_i64());
    let logs = &top["logs"];
    let title = logs[0]["text"]
        .as_str()
        .and_then(|t| t.strip_prefix("Moving "))
        .and_then(|t| t.rsplit_once(" to "))
        .map(|(title, _)| title.to_string());
    let (Some(code), Some(title)) = (code, title) else {
        return golden.clone();
    };
    let mut out = golden.clone();
    // The recorded argv `[old, new, /MOVE, /MIR, ...]` becomes `[old, new, /E, ...]`: each flag is rewritten by whole
    // value, so a planted edit in any other argument (a `/PURGE` where `/MIR` was) is still seen.
    let args = top["spawnCalls"][0]["args"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if args.iter().any(|a| a == "/MIR" || a == "/MOVE") {
        let rewritten: Vec<Value> = args
            .iter()
            .filter(|a| *a != "/MOVE")
            .flat_map(|a| {
                if a == "/MIR" {
                    // WR-01: the bounded retries follow the copy flag.
                    vec![json!("/E"), json!("/R:2"), json!("/W:5")]
                } else {
                    vec![a.clone()]
                }
            })
            .collect();
        out = planted(
            &out,
            &["spawnCalls", "0", "args"],
            Json::from(Value::Array(rewritten)),
        );
    }
    if code == 0 && logs[1]["level"] == "error" && logs[1]["text"] == "Error: " {
        out = planted(
            &out,
            &["logs", "1"],
            Json::from(json!({
                "level": "info", "prefix": "Backend", "text": format!("Finished Moving {title}")
            })),
        );
    }
    if code >= 8 && top["calls"][0]["result"]["status"] == "done" {
        let error = format!("robocopy exited with code {code}");
        let old = top["input"]["oldInstallPath"].clone();
        let new_base = arg_of(top["calls"][0]["call"].as_str().unwrap_or("")).unwrap_or_default();
        let recorded = format!(
            "{new_base}/{}",
            folder_of(old.as_str().unwrap_or("")).unwrap_or("")
        );
        out = planted(
            &out,
            &["calls", "0", "result"],
            Json::from(json!({ "status": "error", "error": error })),
        );
        out = planted(&out, &["runnerCalls"], Json::from(json!([])));
        out = planted(&out, &["input", "runnerScript"], Json::from(json!([])));
        out = planted(
            &out,
            &["logs"],
            Json::from(json!([
                logs[0],
                { "level": "error", "prefix": "Backend", "text": format!("Error: {error}") },
                {
                    "level": "error", "prefix": "Legendary",
                    "text": format!("Error moving {title} to {new_base} {error}")
                }
            ])),
        );
        // The library is as it was: the recorded destination is the old install path.
        let state = out.get("state").cloned().unwrap_or(Json::Null);
        out = planted(
            &out,
            &["state"],
            put_back(&state, &recorded, old.as_str().unwrap_or("")),
        );
    }
    out
}

/// `value` with every string equal to `from` replaced by `to`.
fn put_back(value: &Json, from: &str, to: &str) -> Json {
    match value {
        Json::Str(text) if text == from => Json::Str(to.to_string()),
        Json::Arr(items) => Json::Arr(items.iter().map(|i| put_back(i, from, to)).collect()),
        Json::Obj(fields) => {
            let mut out = Obj::new();
            for (key, item) in fields.iter() {
                out.insert_js(key.clone(), put_back(item, from, to));
            }
            Json::Obj(out)
        }
        other => other.clone(),
    }
}

/// The skip-move delta (D-48 D, `legendary-move-undoes-when-the-record-fails`): the two cases whose `legendary move
/// --skip-move` failed were recorded as a move that is done with the record pointing at the new folder. Rust moves the
/// files back and answers an error naming what legendary said, with the library on the old install path. What the
/// move back adds (its calls, its log lines) is [`Undo`].
fn skip_move_deltas(golden: &Json) -> Json {
    let top = golden.to_value();
    let failed = top["logs"].as_array().into_iter().flatten().any(|line| {
        line["text"]
            .as_str()
            .is_some_and(|t| t.starts_with("Failed to set install path for "))
    });
    if !failed || top["calls"][0]["result"]["status"] != "done" {
        return golden.clone();
    }
    let old = top["input"]["oldInstallPath"].clone();
    let new_base = arg_of(top["calls"][0]["call"].as_str().unwrap_or("")).unwrap_or_default();
    let recorded = format!(
        "{new_base}/{}",
        folder_of(old.as_str().unwrap_or("")).unwrap_or("")
    );
    let record_error = record_error_of(&top).unwrap_or_default();
    let mut out = planted(
        golden,
        &["calls", "0", "result"],
        Json::from(json!({ "status": "error", "error": undone_answer(&record_error) })),
    );
    let state = out.get("state").cloned().unwrap_or(Json::Null);
    out = planted(
        &out,
        &["state"],
        put_back(&state, &recorded, old.as_str().unwrap_or("")),
    );
    out
}

/// What the op answers when the files were moved back.
fn undone_answer(record_error: &str) -> String {
    format!(
        "Could not record the new install path ({record_error}); the files are back in the old folder"
    )
}

/// What legendary said, from the golden's `Failed to set install path for <app>: <error>` line.
fn record_error_of(top: &Value) -> Option<String> {
    let prefix = format!("Failed to set install path for {APP}: ");
    top["logs"].as_array()?.iter().find_map(|line| {
        line["text"]
            .as_str()?
            .strip_prefix(&prefix)
            .map(str::to_string)
    })
}

/// The mover's calls and the log lines of the move back, as Rust makes them after a failed record.
struct Undo {
    calls: Vec<MoveCall>,
    logs: Vec<(String, String, String)>,
}

/// The move back of a [`skip_move_deltas`] case, derived from the forward move's own expected calls and log lines: the
/// same program with the destination as its origin and the old install as its destination, and the safety check and
/// removal of the new folder (on both OSes since WR-02).
fn undo_of(
    rig: &Rig,
    top: &Value,
    new_base: &str,
    forward_calls: &[MoveCall],
    forward_logs: &[(String, String, String)],
) -> Result<Undo, String> {
    let windows = top["platform"] == "windows";
    let old = rig.expand(
        top["input"]["oldInstallPath"]
            .as_str()
            .ok_or("oldInstallPath")?,
    );
    let name = folder_of(&old)?;
    let destination = destination_text(windows, new_base, name);
    let back_parent = gamelib_legendary::library::dirname(windows, &old);
    let back_destination = destination_text(windows, &back_parent, name);
    let mut calls = Vec::new();
    if windows {
        let Some(MoveCall::Spawn { command, args }) = forward_calls.first() else {
            return Err("the forward move is not one robocopy run".to_string());
        };
        let mut back = vec![destination.clone(), back_destination.clone()];
        back.extend(args[2..].iter().cloned());
        calls.push(MoveCall::Spawn {
            command: command.clone(),
            args: back,
        });
        // WR-02: the move back copies too, so the new folder goes through gamelib-safety after it.
        let request = expected_request_of(rig, &destination, &old, &back_destination, &back_parent);
        calls.push(MoveCall::Check(request.clone()));
        calls.push(MoveCall::Remove(request));
    } else {
        for call in forward_calls {
            if let MoveCall::Probe { .. } = call {
                calls.push(call.clone());
            }
        }
        let Some(MoveCall::Spawn { command, args }) = forward_calls
            .iter()
            .find(|c| matches!(c, MoveCall::Spawn { .. }))
        else {
            return Err("the forward move has no rsync run".to_string());
        };
        let mut back = args[..args.len() - 2].to_vec();
        back.push(format!("{destination}/"));
        back.push(back_destination.clone());
        calls.push(MoveCall::Spawn {
            command: command.clone(),
            args: back,
        });
        let request = expected_request_of(rig, &destination, &old, &back_destination, &back_parent);
        calls.push(MoveCall::Check(request.clone()));
        calls.push(MoveCall::Remove(request));
    }

    // The mover's lines of the forward move (between `Moving` and legendary's complaint) are the move back's too: the
    // folders are `<path>` in both.
    let failed_at = forward_logs
        .iter()
        .position(|(_, _, text)| text.starts_with("Failed to set install path for "))
        .ok_or("no Failed to set install path line")?;
    let title = forward_logs[0]
        .2
        .strip_prefix("Moving ")
        .and_then(|t| t.rsplit_once(" to "))
        .map(|(title, _)| title.to_string())
        .ok_or("the first line is not Moving <title> to <path>")?;
    let mut logs: Vec<_> = forward_logs[1..failed_at].to_vec();
    logs.push((
        "error".to_string(),
        "Legendary".to_string(),
        format!(
            "Error moving {title} to <path> legendary could not record the new install path; the files were moved back"
        ),
    ));
    Ok(Undo { calls, logs })
}

// ---------------------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------------------

fn replay_case(id: &str, golden: &Json) -> Result<(), String> {
    let golden = &skip_move_deltas(&robocopy_deltas(golden));
    let top = golden.to_value();
    check(top["case"] == id && top["flow"] == "moveInstall", || {
        "the case is not this replay's".to_string()
    })?;
    const KNOWN_KEYS: [&str; 13] = [
        "case",
        "flow",
        "seed",
        "platform",
        "input",
        "meta",
        "calls",
        "runnerCalls",
        "rustInvocations",
        "spawnCalls",
        "processCalls",
        "storeWrites",
        "frontend",
    ];
    for key in top.as_object().ok_or("the case is not an object")?.keys() {
        check(
            KNOWN_KEYS.contains(&key.as_str()) || ["logs", "state"].contains(&key.as_str()),
            || format!("the golden has a facet this replay does not compare: {key}"),
        )?;
    }
    let rig = rig(&top);
    let calls = top["calls"].as_array().ok_or("no calls")?;
    check(calls.len() == 1, || {
        format!("{} calls, the replay runs one", calls.len())
    })?;
    let label = calls[0]["call"].as_str().ok_or("a call's label")?;
    check(label.starts_with("moveInstall("), || {
        format!("{label}: not a moveInstall call")
    })?;
    let new_base = rig.expand(&arg_of(label)?);
    let mut rewrite = if top["platform"] == "windows" {
        Some(win32_rewrite(&rig, &top, &new_base)?)
    } else {
        None
    };

    let got = dispatch_sync(
        OP,
        &[
            json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [] }),
            host(),
        ],
        &rig.ctx,
    )
    .map_err(|e| format!("{label}: Rust threw {e:?}"))?;
    check(got == calls[0]["result"], || {
        format!("{label}: result {got}, golden {}", calls[0]["result"])
    })?;

    // The legendary runner: `changeGameInstallPath`'s `move --skip-move`, once the files moved.
    check(rig.runner.misses().is_empty(), || {
        format!("unscripted runner calls: {:?}", rig.runner.misses())
    })?;
    check(rig.runner.unconsumed().is_empty(), || {
        format!("unconsumed runner steps: {:?}", rig.runner.unconsumed())
    })?;
    let mut want_runs = expand_runner_calls(&rig, &top["runnerCalls"]);
    if let Some(rewrite) = rewrite.as_mut() {
        rewrite.runner_calls(&new_base, &mut want_runs);
    }
    let got_runs = Value::Array(rig.runner.calls());
    check(got_runs == want_runs, || {
        format!("runner calls differ.\nRust:   {got_runs}\ngolden: {want_runs}")
    })?;

    // The probe, the spawns and the delete.
    check(rig.mover.misses().is_empty(), || {
        format!("unscripted mover calls: {:?}", rig.mover.misses())
    })?;
    check(rig.mover.unconsumed() == 0, || {
        "unconsumed mover steps".to_string()
    })?;
    let mut want_calls = expected_calls(&rig, &top, &new_base)?;
    if let Some(rewrite) = rewrite.as_mut() {
        rewrite.spawns(&mut want_calls);
    }
    let undone = skip_move_fails(&top["input"]) && top["calls"][0]["result"]["status"] == "error";
    let mut want_logs = expected_logs(&rig, &top, &new_base)?;
    if undone {
        let undo = undo_of(&rig, &top, &new_base, &want_calls, &want_logs)?;
        want_calls.extend(undo.calls);
        want_logs.extend(undo.logs);
    }
    let got_calls = rig.mover.calls();
    check(got_calls == want_calls, || {
        format!("mover calls differ.\nRust:   {got_calls:?}\ngolden: {want_calls:?}")
    })?;
    check(
        top["rustInvocations"].as_array().is_some_and(Vec::is_empty)
            && top["storeWrites"].as_array().is_some_and(Vec::is_empty),
        || "the golden asks Rust for something or writes a store".to_string(),
    )?;

    // What the renderer was sent: the `moving` progress messages.
    let want_frontend: Vec<Value> = top["frontend"].as_array().ok_or("no frontend")?.to_vec();
    let got_frontend: Vec<Value> = rig
        .emitter
        .pushed()
        .into_iter()
        .map(|(channel, args)| {
            assert_eq!(args.len(), 1, "a message carries one payload");
            json!({ "channel": channel, "payload": args[0] })
        })
        .collect();
    check(got_frontend == want_frontend, || {
        format!("renderer messages differ.\nRust:   {got_frontend:?}\ngolden: {want_frontend:?}")
    })?;

    // The log lines, in order, and none of them names a folder.
    let got_logs = rig.recorder.lines.lock().unwrap().clone();
    check(want_logs.len() == got_logs.len(), || {
        format!(
            "{} log lines, expected {}: {got_logs:?}",
            got_logs.len(),
            want_logs.len()
        )
    })?;
    let old = rig.expand(
        top["input"]["oldInstallPath"]
            .as_str()
            .ok_or("oldInstallPath")?,
    );
    let root_text = rig.root.to_string_lossy().into_owned();
    for ((level, prefix, text), (want_level, want_prefix, want_text)) in
        got_logs.iter().zip(&want_logs)
    {
        check(
            level_name(*level) == want_level && prefix.as_str() == want_prefix && text == want_text,
            || {
                format!("log {text:?} at {level:?} ({prefix:?}), expected {want_text:?} ({want_prefix}, {want_level})")
            },
        )?;
        check(
            !text.contains(&root_text) && !text.contains(&old) && !text.contains("://"),
            || format!("log line carries a path or a URL: {text:?}"),
        )?;
    }

    // The library state: the new install path on a move that worked, the old one otherwise.
    let mut want_state = expand_json(&rig, golden.get("state").ok_or("no state")?);
    if let Some(rewrite) = rewrite.as_mut() {
        want_state = rewrite.state(&want_state);
        rewrite.check_not_vacuous(&top)?;
    }
    let got_state = state_snapshot(&rig.ctx);
    check(got_state == want_state, || {
        format!(
            "state differs.\nRust:   {}\ngolden: {}",
            String::from_utf8_lossy(&json::to_compact_bytes(&got_state)),
            String::from_utf8_lossy(&json::to_compact_bytes(&want_state))
        )
    })
}

fn golden_of(id: &str) -> Json {
    let path = golden_dir(SLICE).join(format!("{id}.json"));
    let bytes =
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    json::parse(&bytes).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

/// The case files of the slice (`deltas.json` and `MANIFEST.json` are not cases).
fn all_ids() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(golden_dir(SLICE))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter_map(|n| n.strip_suffix(".json").map(str::to_string))
        .filter(|n| n.starts_with("move--"))
        .collect();
    ids.sort();
    ids
}

fn planted(golden: &Json, path: &[&str], with: Json) -> Json {
    fn walk(node: &mut Json, path: &[&str], with: Json) {
        let Some((head, rest)) = path.split_first() else {
            *node = with;
            return;
        };
        let child = match node {
            Json::Obj(fields) => fields.get_mut(head),
            Json::Arr(items) => head.parse::<usize>().ok().and_then(|i| items.get_mut(i)),
            _ => None,
        };
        walk(
            child.unwrap_or_else(|| panic!("no {head} on the way")),
            rest,
            with,
        );
    }
    let mut copy = golden.clone();
    walk(&mut copy, path, with);
    copy
}

fn text(value: &str) -> Json {
    Json::Str(value.to_string())
}

// ---------------------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------------------

/// The tracer: one gnu rsync move through `legendary_move_install` equals its golden case, and the old folder's delete
/// is the safety check and the safety removal of one request, never a spawned `rm`.
#[test]
fn tracer_moves_with_gnu_rsync_and_removes_the_old_folder_through_safety() {
    let golden = golden_of(TRACER);
    replay_case(TRACER, &golden).unwrap_or_else(|e| panic!("{e}"));

    let top = golden.to_value();
    let rig = rig(&top);
    let new_base = rig.expand("<HOME>/Moved");
    let got = dispatch_sync(
        OP,
        &[
            json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [] }),
            host(),
        ],
        &rig.ctx,
    )
    .unwrap();
    assert_eq!(got, json!({ "status": "done" }));
    let calls = rig.mover.calls();
    let names: Vec<&str> = calls
        .iter()
        .map(|c| match c {
            MoveCall::Probe { command, .. } | MoveCall::Spawn { command, .. } => command.as_str(),
            MoveCall::Check(_) => "check",
            MoveCall::Remove(_) => "remove",
        })
        .collect();
    assert_eq!(names, ["rsync", "rsync", "check", "remove"]);
    assert!(
        !calls
            .iter()
            .any(|c| matches!(c, MoveCall::Spawn { command, .. } if command == "rm")),
        "an rm was spawned"
    );
}

#[test]
fn every_golden_move_case_replays() {
    let ids = all_ids();
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, MOVE_FLOOR, "MANIFEST count");
    assert_eq!(floor, MOVE_FLOOR, "MANIFEST floor");
    assert_eq!(ids.len(), count, "case files on disk");
    let mut failures = Vec::new();
    for id in &ids {
        if let Err(error) = replay_case(id, &golden_of(id)) {
            failures.push(format!("{id}: {error}"));
        }
    }
    println!("golden move: compared {} floor {MOVE_FLOOR}", ids.len());
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        ids.len(),
        failures.join("\n\n")
    );
    assert!(ids.len() >= MOVE_FLOOR, "fewer cases than the floor");
}

/// Every comparison must be able to fail: each edit below is a copy of a case that Rust must refuse.
#[test]
fn a_planted_mismatch_in_any_part_of_a_case_fails_the_replay() {
    let golden = golden_of(TRACER);
    assert!(
        replay_case(TRACER, &golden).is_ok(),
        "the unedited case replays"
    );
    for (what, path, with) in [
        (
            "a call's result",
            vec!["calls", "0", "result", "status"],
            text("error"),
        ),
        (
            "the legendary argv",
            vec!["runnerCalls", "0", "commandParts", "3"],
            text("--no-https"),
        ),
        (
            "the abort id",
            vec!["runnerCalls", "0", "abortId"],
            text("other"),
        ),
        (
            "the rsync argv",
            vec!["spawnCalls", "0", "args", "3"],
            text("--delete"),
        ),
        (
            "the probe's timeout",
            vec!["processCalls", "0", "timeoutMs"],
            Json::from(json!(1000)),
        ),
        (
            "the old folder's removal",
            vec!["spawnCalls", "1", "args", "1"],
            text("/Games/Other"),
        ),
        (
            "a renderer message",
            vec!["frontend", "1", "payload", "progress", "percent"],
            Json::from(json!(26)),
        ),
        (
            "a renderer message's file",
            vec!["frontend", "2", "payload", "progress", "file"],
            text("data/other.bin"),
        ),
        (
            "a log line",
            vec!["logs", "2", "text"],
            text("Finished Moving Something Else"),
        ),
        (
            "a log line's prefix",
            vec!["logs", "0", "prefix"],
            text("Backend"),
        ),
        (
            "the installed set of the library state",
            vec!["state", "installedGames"],
            Json::from(json!([])),
        ),
        (
            "an ask of Rust",
            vec!["rustInvocations"],
            Json::from(json!([["shortcuts_add", [null]]])),
        ),
    ] {
        let edited = planted(&golden, &path, with);
        assert!(
            replay_case(TRACER, &edited).is_err(),
            "a planted mismatch in {what} was not seen"
        );
    }
}

/// The cases of other branches get the same treatment: one edit each that must be seen.
#[test]
fn a_planted_mismatch_in_the_other_branches_fails_the_replay() {
    for (id, path, with, what) in [
        (
            "move--mac--openrsync-moves-with-its-own-flags",
            vec!["spawnCalls", "0", "args", "2"],
            text("--no-human-readable"),
            "the openrsync argv",
        ),
        (
            "move--mac--mv-failing-is-an-error",
            vec!["calls", "0", "result", "error"],
            text("other"),
            "the mv error",
        ),
        (
            "move--mac--rsync-probe-timing-out-falls-back-to-mv",
            vec!["spawnCalls", "0", "command"],
            text("rsync"),
            "the fallback command",
        ),
        (
            "move--mac--rsync-partial-transfer-is-an-error-and-keeps-the-old-folder",
            vec!["spawnCalls"],
            Json::from(
                json!([{ "command": "rm", "args": ["-rf", "/Games/Oracle/a65a0afe57db4cd1ae1d3f38e5c536a2"] }]),
            ),
            "a removal after a partial transfer",
        ),
        (
            "move--windows--robocopy-code-1-logs-finished-moving",
            vec!["frontend", "1", "payload", "progress", "file"],
            text("other"),
            "the robocopy file name",
        ),
        (
            "move--windows--robocopy-code-1-logs-finished-moving",
            vec!["spawnCalls", "0", "args", "1"],
            text("<HOME>/Elsewhere/a65a0afe57db4cd1ae1d3f38e5c536a2"),
            "the robocopy destination",
        ),
        (
            "move--windows--robocopy-code-1-logs-finished-moving",
            vec!["runnerCalls", "0", "commandParts", "2"],
            text("<HOME>/Elsewhere"),
            "the legendary parent folder",
        ),
        (
            "move--windows--robocopy-code-0-logs-the-stderr-as-an-error-and-is-done",
            vec!["logs", "1", "level"],
            text("info"),
            "the code-0 case's Finished Moving line",
        ),
        (
            "move--windows--robocopy-code-1-logs-finished-moving",
            vec!["spawnCalls", "0", "args", "3"],
            text("/PURGE"),
            "the robocopy copy flag",
        ),
        (
            "move--windows--robocopy-code-8-is-still-done",
            vec!["calls", "0", "result", "status"],
            text("error"),
            "the code-8 case's answer",
        ),
        (
            "move--mac--no-install-path-is-an-error",
            vec!["calls", "0", "result", "error"],
            text("No path"),
            "the no install path error",
        ),
    ] {
        let golden = golden_of(id);
        replay_case(id, &golden).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(
            replay_case(id, &planted(&golden, &path, with)).is_err(),
            "{id}: a planted mismatch in {what} was not seen"
        );
    }
}

/// G-91-1 G2: a windows case records robocopy's destination, the library's install path and the folder legendary is
/// given in win32 form, whatever the host is: it is the replay's rewrite that is shown to be true here, not a host join.
#[test]
fn a_windows_case_records_the_win32_destination() {
    let id = "move--windows--robocopy-code-1-logs-finished-moving";
    let golden = golden_of(id);
    replay_case(id, &golden).unwrap_or_else(|e| panic!("{e}"));
    let top = golden.to_value();
    let rig = rig(&top);
    let new_base = rig.expand("<HOME>/Moved");
    let got = dispatch_sync(
        OP,
        &[
            json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [] }),
            host(),
        ],
        &rig.ctx,
    )
    .unwrap();
    assert_eq!(got, json!({ "status": "done" }));
    let destination = win32_text(&format!("{new_base}/{APP}"));
    assert!(
        destination.ends_with(r"\home\Moved\a65a0afe57db4cd1ae1d3f38e5c536a2"),
        "{destination}"
    );
    let calls = rig.mover.calls();
    // The robocopy run, then the old folder's safety check and removal (WR-02).
    let [MoveCall::Spawn { command, args }, MoveCall::Check(_), MoveCall::Remove(_)] =
        calls.as_slice()
    else {
        panic!("one robocopy run, a check and a removal expected: {calls:?}")
    };
    assert_eq!(command, "robocopy");
    assert_eq!(args[1], destination);
    assert!(!destination.contains('/'), "{destination}");
    let state = state_snapshot(&rig.ctx).to_value();
    assert_eq!(state["installedGames"][0][1]["install_path"], destination);
    let runs = rig.runner.calls();
    assert_eq!(runs[0]["commandParts"][2], json!(win32_text(&new_base)));
    if cfg!(not(windows)) {
        // The form does not come from the host.
        assert!(destination.starts_with('\\'), "{destination}");
    }
}

/// D-48 D: a robocopy that failed (the synthetic code-8 case) answers an error naming the code, logs it, does not ask
/// legendary to record the new folder and leaves the library on the old install path.
#[test]
fn a_robocopy_failure_answers_an_error_and_records_nothing() {
    let id = "move--windows--robocopy-code-8-is-still-done";
    let golden = golden_of(id);
    replay_case(id, &golden).unwrap_or_else(|e| panic!("{e}"));
    let top = robocopy_deltas(&golden).to_value();
    let rig = rig(&top);
    let new_base = rig.expand("<HOME>/Moved");
    let got = dispatch_sync(
        OP,
        &[
            json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [] }),
            host(),
        ],
        &rig.ctx,
    )
    .unwrap();
    assert_eq!(
        got,
        json!({ "status": "error", "error": "robocopy exited with code 8" })
    );
    assert!(
        rig.runner.calls().is_empty(),
        "legendary was asked to record"
    );
    let state = state_snapshot(&rig.ctx).to_value();
    assert_eq!(
        state["installedGames"][0][1]["install_path"],
        json!(format!("/Games/Oracle/{APP}"))
    );
    let lines = rig.recorder.lines.lock().unwrap().clone();
    assert!(
        !lines
            .iter()
            .any(|(_, _, text)| text.starts_with("Finished Moving")),
        "{lines:?}"
    );
}

/// D-30: a delete the safety check refuses (or cannot judge) leaves the folder, logs one warning with the reason
/// category, and the move still answers done with the new path recorded.
#[test]
fn a_refused_or_unknown_safety_verdict_leaves_the_old_folder_and_the_move_is_done() {
    let golden = golden_of(TRACER);
    let top = golden.to_value();
    for (check, reason, category) in [
        (Tri::No, Reason::NestedKnownInstall, "nested-known-install"),
        (Tri::No, Reason::IsProtectedRoot, "is-protected-root"),
        (
            Tri::Unknown,
            Reason::KnownInstallsUnreadable,
            "known-installs-unreadable",
        ),
    ] {
        let mover = mover_of(&top["input"]).removing(ScriptedRemoval {
            check,
            check_reason: reason,
            ..ScriptedRemoval::default()
        });
        let rig = build_rig(&top, mover);
        let new_base = rig.expand("<HOME>/Moved");
        let got = dispatch_sync(
            OP,
            &[
                json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [] }),
                host(),
            ],
            &rig.ctx,
        )
        .unwrap();
        assert_eq!(got, json!({ "status": "done" }));
        let calls = rig.mover.calls();
        assert!(
            calls.iter().any(|c| matches!(c, MoveCall::Check(_)))
                && !calls.iter().any(|c| matches!(c, MoveCall::Remove(_))),
            "the check ran and no removal followed: {calls:?}"
        );
        let warnings: Vec<String> = rig
            .recorder
            .lines
            .lock()
            .unwrap()
            .iter()
            .filter(|(level, _, _)| *level == Level::Warning)
            .map(|(_, _, text)| text.clone())
            .collect();
        assert_eq!(
            warnings,
            [format!("Left the old install folder in place: {category}")]
        );
        // The library took the new path all the same: the files did move.
        let state = state_snapshot(&rig.ctx).to_value();
        assert_eq!(
            state["installedGames"][0][1]["install_path"],
            format!("{}/Moved/{APP}", rig.root.join("home").to_string_lossy())
        );
    }
}

/// D-48 D: every store's installs reach the old folder's safety request, joined with this crate's own; a list the
/// caller could not read (`null`) reaches it as `null`, which the guard refuses (D-30). The replay's mover is scripted,
/// so what is checked is the request the guard is handed.
#[test]
fn the_old_folder_delete_is_asked_with_every_stores_installs() {
    let golden = golden_of(TRACER);
    let top = golden.to_value();
    let run = |known: Value| -> Value {
        let rig = rig(&top);
        let new_base = rig.expand("<HOME>/Moved");
        let got = dispatch_sync(
            OP,
            &[
                json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": known }),
                host(),
            ],
            &rig.ctx,
        )
        .unwrap();
        assert_eq!(got, json!({ "status": "done" }));
        let calls = rig.mover.calls();
        let Some(MoveCall::Check(request)) = calls.iter().find(|c| matches!(c, MoveCall::Check(_)))
        else {
            panic!("no safety check: {calls:?}")
        };
        request.clone()
    };
    let old = format!("/Games/Oracle/{APP}");
    let gog = json!({ "key": "gog:1207658924", "path": "/Games/Other/The Witcher" });
    let request = run(json!([gog]));
    assert_eq!(
        request["knownInstalls"],
        json!([gog, { "key": format!("legendary:{APP}"), "path": old }])
    );
    // A legendary install the caller names too is not listed twice.
    let own = json!({ "key": format!("legendary:{APP}"), "path": old });
    assert_eq!(run(json!([own]))["knownInstalls"], json!([own]));
    // The list could not be read: the guard is handed `null` and refuses the delete.
    assert_eq!(run(Value::Null)["knownInstalls"], Value::Null);
}

/// T-98.2-40: another store's install inside the old folder refuses the move before anything runs.
#[test]
fn another_stores_install_inside_the_old_folder_refuses_the_move() {
    let top = golden_of(TRACER).to_value();
    let rig = rig(&top);
    let new_base = rig.expand("<HOME>/Moved");
    let inside = format!("/Games/Oracle/{APP}/gog/The Witcher");
    let got = dispatch_sync(
        OP,
        &[
            json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [
                { "key": "gog:1207658924", "path": inside }
            ] }),
            host(),
        ],
        &rig.ctx,
    )
    .unwrap();
    assert_eq!(
        got,
        json!({ "status": "error",
                "error": gamelib_launch::move_install::SOURCE_HOLDS_INSTALL })
    );
    assert!(rig.mover.calls().is_empty(), "{:?}", rig.mover.calls());
}

/// A destination in another store's install folder refuses the move before anything runs, and the answer names that game.
#[test]
fn a_destination_inside_another_stores_install_refuses_the_move_and_names_it() {
    let top = golden_of(TRACER).to_value();
    let rig = rig(&top);
    let new_base = rig.expand("<HOME>/Moved");
    let got = dispatch_sync(
        OP,
        &[
            json!({ "appName": APP, "newInstallPath": new_base,
                "knownInstalls": [{ "key": "gog:1207658924", "path": new_base }],
                "knownTitles": { "gog:1207658924": "The Witcher" } }),
            host(),
        ],
        &rig.ctx,
    )
    .unwrap();
    assert_eq!(
        got,
        json!({ "status": "error",
                "error": gamelib_launch::move_install::destination_inside(Some("The Witcher")) })
    );
    assert!(rig.mover.calls().is_empty(), "{:?}", rig.mover.calls());
}

/// T-98.2-40: legendary records an installed DLC on its own, at the base game's folder. That record is part of the game
/// being moved, not another one; a record there that is not a DLC is another game.
#[test]
fn the_games_own_dlc_record_does_not_refuse_the_move() {
    let top = golden_of(TRACER).to_value();
    let old = format!("/Games/Oracle/{APP}");
    for is_dlc in [true, false] {
        let rig = rig(&top);
        rig.ctx.library().installed_games.insert(
            "oracleExtra".to_string(),
            Json::from(json!({ "install_path": old, "is_dlc": is_dlc })),
        );
        let new_base = rig.expand("<HOME>/Moved");
        let got = dispatch_sync(
            OP,
            &[
                json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [] }),
                host(),
            ],
            &rig.ctx,
        )
        .unwrap();
        if is_dlc {
            assert_eq!(got, json!({ "status": "done" }));
        } else {
            assert_eq!(got["status"], json!("error"), "{got}");
            assert!(rig.mover.calls().is_empty(), "{:?}", rig.mover.calls());
        }
    }
}

/// A `legendary move` run that prints nothing and exits `code`.
fn move_step(code: i32) -> RunnerScriptStep {
    RunnerScriptStep::for_subcommand("move", "inline").with_inline(Transcript {
        case_id: "inline".to_string(),
        chunks: Vec::new(),
        meta: json!({ "source": "synthetic", "exit": { "code": code, "signal": null } }),
    })
}

const DLC: &str = "oracleExtra";

/// The tracer's rig with a DLC recorded at the game's folder, `codes` as the exits of the legendary runs, and
/// `mover`.
fn rig_with_dlc(top: &Value, codes: &[i32], mover: ScriptedMover) -> Rig {
    let mut rig = build_rig(top, mover);
    let runner = ScriptedRunner::new(codes.iter().map(|c| move_step(*c)).collect(), Vec::new());
    rig.ctx = rig.ctx.clone().with_runner(runner.clone());
    rig.runner = runner;
    rig.ctx.library().installed_games.insert(
        DLC.to_string(),
        Json::from(json!({ "install_path": format!("/Games/Oracle/{APP}"), "is_dlc": true })),
    );
    rig
}

fn recorded_path(rig: &Rig, app: &str) -> String {
    let state = rig.ctx.library();
    let Some(Json::Obj(entry)) = state.installed_games.get(app) else {
        panic!("no record of {app}")
    };
    entry
        .get("install_path")
        .and_then(Json::as_str)
        .expect("an install path")
        .to_string()
}

/// The app names of the `legendary move` runs, in order.
fn moved_apps(rig: &Rig) -> Vec<String> {
    rig.runner
        .calls()
        .iter()
        .map(|call| {
            let parts = strings(&call["commandParts"], rig);
            assert_eq!(parts[0], "move", "{parts:?}");
            assert_eq!(parts[2], rig.expand("<HOME>/Moved"), "{parts:?}");
            assert!(parts.contains(&"--skip-move".to_string()), "{parts:?}");
            parts[1].clone()
        })
        .collect()
}

fn move_to_moved(rig: &Rig, known: Value) -> Value {
    let args = json!({
        "appName": APP, "newInstallPath": rig.expand("<HOME>/Moved"), "knownInstalls": known
    });
    dispatch_sync(OP, &[args, host()], &rig.ctx).unwrap()
}

/// The records of a title's DLC follow it: legendary is told of each after the title, and the old folder's delete is
/// not asked about them, whether this crate or the caller lists them. Another game's record stays in the request.
#[test]
fn a_dlc_record_follows_the_game_and_does_not_keep_the_old_folder() {
    let top = golden_of(TRACER).to_value();
    let rig = rig_with_dlc(&top, &[0, 0], mover_of(&top["input"]));
    let gog = json!({ "key": "gog:1207658924", "path": "/Games/Other/The Witcher" });
    let old = format!("/Games/Oracle/{APP}");
    let listed = json!({ "key": format!("legendary:{DLC}"), "path": old });
    assert_eq!(
        move_to_moved(&rig, json!([gog, listed])),
        json!({ "status": "done" })
    );

    let calls = rig.mover.calls();
    let Some(MoveCall::Remove(request)) = calls.iter().find(|c| matches!(c, MoveCall::Remove(_)))
    else {
        panic!("the old folder was not removed: {calls:?}")
    };
    assert_eq!(
        request["knownInstalls"],
        json!([gog, { "key": format!("legendary:{APP}"), "path": old }])
    );
    assert_eq!(moved_apps(&rig), [APP, DLC]);
    let new = rig.expand(&format!("<HOME>/Moved/{APP}"));
    assert_eq!(recorded_path(&rig, APP), new);
    assert_eq!(recorded_path(&rig, DLC), new);
}

/// A DLC that legendary could not record keeps its old path here as it does there; the game's move is done.
#[test]
fn a_dlc_legendary_could_not_record_keeps_its_path_and_the_move_is_done() {
    let top = golden_of(TRACER).to_value();
    let rig = rig_with_dlc(&top, &[0, 1], mover_of(&top["input"]));
    assert_eq!(move_to_moved(&rig, json!([])), json!({ "status": "done" }));
    assert_eq!(moved_apps(&rig), [APP, DLC]);
    assert_eq!(
        recorded_path(&rig, APP),
        rig.expand(&format!("<HOME>/Moved/{APP}"))
    );
    assert_eq!(recorded_path(&rig, DLC), format!("/Games/Oracle/{APP}"));
    let wanted = format!("Failed to set install path for {DLC}: ");
    let lines = rig.recorder.lines.lock().unwrap();
    assert!(
        lines
            .iter()
            .any(|(level, _, text)| *level == Level::Error && text.starts_with(&wanted)),
        "{lines:?}"
    );
}

/// A game that could not be recorded goes back, and its DLC was never touched.
#[test]
fn a_game_that_could_not_be_recorded_leaves_its_dlc_record_alone() {
    let top = golden_of(TRACER).to_value();
    let back = with_back_move(
        mover_of(&top["input"]),
        &top["input"],
        ScriptedRun::exiting(Some(0)),
    );
    let rig = rig_with_dlc(&top, &[1], back);
    assert_eq!(move_to_moved(&rig, json!([]))["status"], json!("error"));
    assert_eq!(moved_apps(&rig), [APP]);
    let old = format!("/Games/Oracle/{APP}");
    assert_eq!(recorded_path(&rig, APP), old);
    assert_eq!(recorded_path(&rig, DLC), old);
}

/// A path the user recorded by hand (`legendary_change_install_path`) takes the DLC along too.
#[test]
fn a_path_recorded_by_hand_takes_the_dlc_along() {
    let top = golden_of(TRACER).to_value();
    let rig = rig_with_dlc(&top, &[0, 0], ScriptedMover::new());
    let new = rig.expand(&format!("<HOME>/Moved/{APP}"));
    dispatch_sync(
        "legendary_change_install_path",
        &[json!({ "appName": APP, "newPath": new }), host()],
        &rig.ctx,
    )
    .unwrap();
    assert_eq!(moved_apps(&rig), [APP, DLC]);
    assert_eq!(recorded_path(&rig, DLC), new);
}

/// D-48 D: legendary could not record the new path, so the files are moved back, the record is put back, and the
/// answer is an error (the replay compares the whole case; this reads the outcome).
#[test]
fn a_record_that_fails_puts_the_files_and_the_record_back() {
    let id = "move--mac--skip-move-failing-is-logged-and-the-move-is-done";
    let golden = golden_of(id);
    replay_case(id, &golden).unwrap_or_else(|e| panic!("{e}"));
    let top = golden.to_value();
    let rig = rig(&top);
    let new_base = rig.expand("<HOME>/Moved");
    let got = dispatch_sync(
        OP,
        &[
            json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [] }),
            host(),
        ],
        &rig.ctx,
    )
    .unwrap();
    assert_eq!(
        got,
        json!({
            "status": "error",
            "error": "Could not record the new install path (Process exited with code 1); the files are back in the old folder"
        })
    );
    let state = state_snapshot(&rig.ctx).to_value();
    let old = format!("/Games/Oracle/{APP}");
    assert_eq!(state["installedGames"][0][1]["install_path"], json!(old));
    let calls = rig.mover.calls();
    let names: Vec<&str> = calls
        .iter()
        .map(|c| match c {
            MoveCall::Probe { command, .. } | MoveCall::Spawn { command, .. } => command.as_str(),
            MoveCall::Check(_) => "check",
            MoveCall::Remove(_) => "remove",
        })
        .collect();
    assert_eq!(
        names,
        ["rsync", "rsync", "check", "remove", "rsync", "rsync", "check", "remove"]
    );
}

/// D-48 D: when the move back fails too, the answer names both folders (so the user knows where the files are), the log
/// line names none, and the record is still put back on the old install path.
#[test]
fn a_record_that_fails_and_a_move_back_that_fails_names_both_folders() {
    let id = "move--mac--skip-move-failing-is-logged-and-the-move-is-done";
    let top = skip_move_deltas(&golden_of(id)).to_value();
    let back = ScriptedRun::exiting(Some(1)).with_stderr("rsync: no space left on device");
    let rig = build_rig(&top, mover_with_back(&top["input"], back));
    let new_base = rig.expand("<HOME>/Moved");
    let got = dispatch_sync(
        OP,
        &[
            json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [] }),
            host(),
        ],
        &rig.ctx,
    )
    .unwrap();
    let old = format!("/Games/Oracle/{APP}");
    let new = format!("{new_base}/{APP}");
    assert_eq!(got["status"], "error");
    let error = got["error"].as_str().unwrap();
    assert!(
        error.contains(&old) && error.contains(&new),
        "the answer names both folders: {error}"
    );
    let state = state_snapshot(&rig.ctx).to_value();
    assert_eq!(state["installedGames"][0][1]["install_path"], json!(old));
    let calls = rig.mover.calls();
    assert_eq!(
        calls
            .iter()
            .filter(|c| matches!(c, MoveCall::Remove(_)))
            .count(),
        1,
        "only the first move removed a folder: {calls:?}"
    );
    let root_text = rig.root.to_string_lossy().into_owned();
    let lines = rig.recorder.lines.lock().unwrap().clone();
    let last = lines.last().unwrap();
    assert_eq!(last.0, Level::Error);
    assert!(
        last.2.starts_with("Error moving Our Free World Demo to <path> legendary could not record the new install path and the files could not be moved back"),
        "{last:?}"
    );
    assert!(
        lines
            .iter()
            .all(|(_, _, text)| !text.contains(&old) && !text.contains(&root_text)),
        "a log line names a folder: {lines:?}"
    );
}

/// An rsync, mv or robocopy that cannot be started is the op's fixed `could-not-start`, and the library is not changed.
#[test]
fn a_program_that_cannot_be_started_is_a_fixed_error_and_changes_nothing() {
    let golden = golden_of(TRACER);
    let top = golden.to_value();
    let mover = ScriptedMover::new()
        .probing(ScriptedRun::exiting(Some(0)).with_chunks(vec![(
            Pipe::Stdout,
            "rsync  version 3.2.7  protocol version 31\n".to_string(),
        )]))
        .spawning(ScriptedRun::not_started());
    let rig = build_rig(&top, mover);
    let new_base = rig.expand("<HOME>/Moved");
    let got = dispatch_sync(
        OP,
        &[
            json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [] }),
            host(),
        ],
        &rig.ctx,
    );
    assert_eq!(got, Err(format!("{OP}:could-not-start")));
    assert!(
        rig.runner.calls().is_empty(),
        "legendary was told of a move that never happened"
    );
    assert!(rig.emitter.pushed().is_empty());
    let state = state_snapshot(&rig.ctx).to_value();
    assert_eq!(
        state["installedGames"][0][1]["install_path"],
        "/Games/Oracle/a65a0afe57db4cd1ae1d3f38e5c536a2"
    );
}

/// 98.2-19, 98.2-20: the caller's protected roots reach the move. The real mover and the real safety guard run over a
/// temporary directory: an old folder that is one of those roots (a default install path, say) is refused before any
/// file is taken, and the same move without the list moves it and removes the old folder. Before 98.2-20 the mover had
/// already taken the files (`rsync --remove-source-files`, or `mv`) when the guard was asked about the folder.
#[cfg(unix)]
#[test]
fn an_old_folder_that_is_a_callers_protected_root_is_never_moved() {
    let top = golden_of(TRACER).to_value();
    for protected in [true, false] {
        let mut rig = rig(&top);
        rig.ctx = rig
            .ctx
            .clone()
            .with_mover(Arc::new(LaunchMover::new(rig.ctx.launch.clone())));
        let old = rig.root.join("games").join(APP);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("Game.exe"), "bytes").unwrap();
        let installed = rig.ctx.paths.config_dir.join("installed.json");
        let record = std::fs::read_to_string(&installed)
            .unwrap()
            .replace(&format!("/Games/Oracle/{APP}"), &old.to_string_lossy());
        std::fs::write(&installed, record).unwrap();
        gamelib_legendary::library::init(&rig.ctx);
        // A DLC recorded in the game's folder does not keep the old folder there.
        rig.ctx.library().installed_games.insert(
            DLC.to_string(),
            Json::from(json!({ "install_path": old.to_string_lossy(), "is_dlc": true })),
        );
        rig.ctx = rig.ctx.clone().with_runner(ScriptedRunner::new(
            vec![move_step(0).repeating()],
            Vec::new(),
        ));
        let new_base = rig.root.join("moved");
        std::fs::create_dir_all(&new_base).unwrap();
        for target in [&old, &new_base] {
            assert!(
                target.starts_with(&rig.root),
                "{target:?} is outside the rig"
            );
        }

        let mut args = json!({ "appName": APP, "newInstallPath": new_base, "knownInstalls": [] });
        if protected {
            args["protectedRoots"] = json!([old]);
        }
        let got = dispatch_sync(OP, &[args, host()], &rig.ctx).unwrap();

        if protected {
            assert_eq!(
                got,
                json!({ "status": "error", "error": gamelib_launch::move_install::SOURCE_PROTECTED })
            );
            assert!(old.join("Game.exe").is_file(), "the files were taken");
            assert!(!new_base.join(APP).exists(), "something was moved");
        } else {
            assert_eq!(got, json!({ "status": "done" }));
            assert!(new_base.join(APP).join("Game.exe").is_file(), "not copied");
            assert!(!old.is_dir(), "the old folder was kept");
        }
    }
}

/// What the op refuses before anything runs.
#[test]
fn the_op_refuses_arguments_that_would_misdirect_the_move() {
    let golden = golden_of(TRACER);
    let top = golden.to_value();
    let rig = rig(&top);
    let abs = rig.expand("<HOME>/Moved");
    for (what, args) in [
        (
            "a relative new path",
            vec![json!({ "appName": APP, "newInstallPath": "Moved" }), host()],
        ),
        (
            "an empty new path",
            vec![json!({ "appName": APP, "newInstallPath": "" }), host()],
        ),
        (
            "an app name that starts with a dash",
            vec![json!({ "appName": "-x", "newInstallPath": abs }), host()],
        ),
        (
            "an app name with a separator",
            vec![json!({ "appName": "../x", "newInstallPath": abs }), host()],
        ),
        (
            "a path with a NUL",
            vec![
                json!({ "appName": APP, "newInstallPath": "/a\u{0}b" }),
                host(),
            ],
        ),
        (
            "an unknown key",
            vec![
                json!({ "appName": APP, "newInstallPath": abs, "force": true }),
                host(),
            ],
        ),
        (
            "no host",
            vec![json!({ "appName": APP, "newInstallPath": abs })],
        ),
    ] {
        assert_eq!(
            dispatch_sync(OP, &args, &rig.ctx),
            Err(format!("{OP}:bad-args")),
            "{what}"
        );
    }
    assert!(rig.mover.calls().is_empty(), "something ran");
    assert!(rig.runner.calls().is_empty(), "legendary ran");
}

/// The op has an app channel (91.1-23 gave it `legendary_move_install`), so it is in `OPS`, not `CLI_ONLY_OPS`.
#[test]
fn the_op_has_an_app_channel() {
    assert!(gamelib_legendary::OPS.contains(&OP));
    assert!(!gamelib_legendary::CLI_ONLY_OPS.contains(&OP));
}

#[test]
fn deltas_names_the_replay_differences() {
    let bytes = std::fs::read(golden_dir(SLICE).join("deltas.json")).unwrap();
    let Json::Obj(deltas) = json::parse(&bytes).unwrap() else {
        panic!("deltas.json is not an object")
    };
    let keys: Vec<&str> = deltas.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        [
            "legendary-move-delete-sees-every-store",
            "legendary-move-logs-under-legendary",
            "legendary-move-undoes-when-the-record-fails",
            "move-folder-without-a-name-is-no-install-path",
            "move-logs-name-no-path",
            "move-old-folder-delete-through-safety",
            "move-refuses-a-destination-inside-another-install",
            // 98.2-20 (2026-12-20): the source check before any file moves.
            "move-refuses-a-protected-or-overlapping-source",
            "move-refuses-a-source-holding-another-install",
            "move-refuses-an-occupied-destination",
            "move-start-failure-text",
            "move-windows-destination-is-win32",
            "move-windows-robocopy-bounds-its-retries",
            "move-windows-robocopy-checks-the-copy-before-the-delete",
            "move-windows-robocopy-copies-then-deletes-through-safety",
            "move-windows-robocopy-copies-without-purging",
            "move-windows-robocopy-exit-code-is-read-by-its-bits"
        ]
    );
    let safety = deltas
        .get("move-old-folder-delete-through-safety")
        .and_then(Json::as_str)
        .unwrap();
    for word in ["rm -rf", "check_removal", "remove_tree", "D-30", "symlink"] {
        assert!(safety.contains(word), "the delta does not say {word}");
    }
    let win32 = deltas
        .get("move-windows-destination-is-win32")
        .and_then(Json::as_str)
        .unwrap();
    for word in ["win32", "D-13", "windows"] {
        assert!(win32.contains(word), "the win32 delta does not say {word}");
    }
    let bits = deltas
        .get("move-windows-robocopy-exit-code-is-read-by-its-bits")
        .and_then(Json::as_str)
        .unwrap();
    for word in [
        "robocopy-code-0",
        "robocopy-code-1",
        "robocopy-code-8",
        "synthetic",
        "D-48",
    ] {
        assert!(
            bits.contains(word),
            "the exit-code delta does not say {word}"
        );
    }
    let purge = deltas
        .get("move-windows-robocopy-copies-without-purging")
        .and_then(Json::as_str)
        .unwrap();
    for word in ["/MIR", "/E", "/MOVE", "D-44", "D-48"] {
        assert!(purge.contains(word), "the purge delta does not say {word}");
    }
    let copies = deltas
        .get("move-windows-robocopy-copies-then-deletes-through-safety")
        .and_then(Json::as_str)
        .unwrap();
    for word in [
        "/MOVE",
        "check_removal",
        "remove_tree",
        "D-30",
        "D-13",
        "D-44",
        "exit below 8",
    ] {
        assert!(copies.contains(word), "the copy delta does not say {word}");
    }
    for (key, value) in deltas.iter() {
        assert!(
            value.as_str().is_some_and(|v| v.len() > 80),
            "{key} has no reason"
        );
    }
}
