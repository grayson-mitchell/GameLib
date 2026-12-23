//! `nile_install` on a real process (92.2-18, D-12, D-13, D-17): the crate's install op runs `gamelib-nile-stub` through the
//! production seam (`CallRunnerSeam` over `call_runner`, a `SpawnClass::Helper` child) and these tests prove, from outside, what
//! the golden replay cannot: progress that streams from a real child to both sinks, an install that ends and records its state,
//! a failed one that records nothing, and a cancel that ends a held run and leaves no process.
//!
//! The stub is the user's alternative binary (`altNileBin`), as in `runner_stub.rs`; the real 92.2-06 install transcript
//! (`golden/install/install-real--darwin`'s `delivered`) reaches it as its script. **A pipe may coalesce chunks**: the stub's
//! paced writes can reach the runner merged, and a merge can add or change updates, so the frames are not compared with the
//! recording here: they are compared with what a new parser makes from the pieces this run delivered.
//! `golden_install.rs` pins the recorded cut's exact frames deterministically; this test pins that a real child's whole output
//! reaches the sink, that the updates sent are exactly the parser's output over those pieces, that they are well-formed on both
//! sinks, in order, with percent never going down, and the log lines and state the install leaves.
#![cfg(feature = "harness")]

mod replay;

use std::time::{Duration, Instant};

use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_nile::ctx::NileCtx;
use gamelib_nile::dispatch;
use gamelib_nile::game::install::stop;
use gamelib_nile::library;
use gamelib_nile::parse::progress::{Action, ProgressParser};
use gamelib_nile::runner::{CallRunnerSeam, NileRunner, SeamFuture};
use gamelib_nile::testing::golden_cases;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

use replay::*;

const STUB: &str = env!("CARGO_BIN_EXE_gamelib-nile-stub");

/// The golden whose recorded output the stub replays.
fn real_install_golden() -> Value {
    golden_cases("install")
        .into_iter()
        .find(|(name, _)| name == "install-real--darwin")
        .expect("the tracer golden is on disk")
        .1
}

fn is_clock(text: &str) -> bool {
    text.len() == 8
        && text.bytes().enumerate().all(|(at, byte)| match at {
            2 | 5 => byte == b':',
            _ => byte.is_ascii_digit(),
        })
}

/// The checks on a run's progress updates that hold on every cut the merge test below runs. The parser reads whatever piece
/// a pipe read returns (TS parity, parse/progress.rs). A real child's reads can merge the stub's writes, and a merge can add
/// or change updates. So this checks only what the merges keep, and `golden_install.rs` pins the recorded cut's exact frames
/// (G-92.2-CI-2, run 50469773343).
fn assert_cut_independent(updates: &[Value]) {
    assert!(!updates.is_empty(), "no progress update");
    for update in updates {
        assert_eq!(update["appName"], APP);
        assert_eq!(update["runner"], "nile");
        assert_eq!(update["status"], "installing");
        let progress = &update["progress"];
        for field in ["bytes", "eta", "percent", "diskSpeed", "downSpeed"] {
            assert!(!progress[field].is_null(), "{update}");
        }
        assert!(
            progress["bytes"]
                .as_str()
                .is_some_and(|b| b.ends_with("MB")),
            "{update}"
        );
        assert!(progress["eta"].as_str().is_some_and(is_clock), "{update}");
    }
    for pair in updates.windows(2) {
        let percent = |at: usize| pair[at]["progress"]["percent"].as_f64();
        assert!(
            percent(0).is_some() && percent(0) <= percent(1),
            "percent went down: {} then {}",
            pair[0],
            pair[1]
        );
    }
}

/// The updates a new parser makes from these pieces, in order, as the payloads the renderer gets.
fn parsed_updates<'a>(pieces: impl IntoIterator<Item = &'a str>) -> Vec<Value> {
    let mut parser = ProgressParser::new();
    pieces
        .into_iter()
        .filter_map(|piece| parser.on_chunk(piece))
        .map(|update| update.payload(APP, Action::Installing))
        .collect()
}

/// The pipe and text of each piece the runner handed the sink.
type Pieces = Arc<Mutex<Vec<(Pipe, String)>>>;

/// Records each piece, then passes it on.
struct RecordingSink {
    inner: Arc<dyn OutputSink>,
    pieces: Pieces,
}

impl OutputSink for RecordingSink {
    fn chunk(&self, pipe: Pipe, text: &str) {
        self.pieces.lock().unwrap().push((pipe, text.to_string()));
        self.inner.chunk(pipe, text);
    }

    fn spawned(&self, pid: u32) {
        self.inner.spawned(pid);
    }

    fn helper_spawned(&self, pid: u32) {
        self.inner.helper_spawned(pid);
    }
}

/// The production seam, with a [`RecordingSink`] around whatever sink a run is handed. It keeps the pieces only, never the
/// sink, so the run's own sink is still dropped when the run ends.
struct DrainProbe {
    real: CallRunnerSeam,
    pieces: Pieces,
}

impl NileRunner for DrainProbe {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        let sink = Arc::new(RecordingSink {
            inner: sink,
            pieces: Arc::clone(&self.pieces),
        });
        self.real.run(args, host, sink)
    }
}

struct Stub {
    world: World,
    tmp: tempfile::TempDir,
    case: Value,
}

impl Stub {
    /// A world over the golden's seed on linux, whose runner is the production seam over the stub.
    fn new(maxed: bool) -> Stub {
        let golden = real_install_golden();
        let mut case = json!({
            "platform": "linux",
            "input": { "seed": golden["input"]["seed"].clone() },
            "delivered": golden["delivered"].clone(),
        });
        case["case"] = json!("install-stub");
        let mut world = world(
            "install-stub",
            &case,
            Script {
                replies: Vec::new(),
                answers: Vec::new(),
                max_workers: maxed.then_some(3),
                no_dialogs: false,
            },
        )
        .expect("the world is built");
        // The user's alternative nile: the stub.
        let config = world.ctx.paths.app_folder.join("config.json");
        let workers = if maxed {
            json!({ "maxWorkers": 3, "altNileBin": STUB })
        } else {
            json!({ "altNileBin": STUB })
        };
        std::fs::write(
            config,
            json!({ "version": "v0", "defaultSettings": workers }).to_string(),
        )
        .unwrap();
        world.ctx = world
            .ctx
            .clone()
            .with_runner(Arc::new(CallRunnerSeam::new(world.ctx.launch.clone())));
        Stub {
            world,
            tmp: tempfile::tempdir().unwrap(),
            case,
        }
    }

    fn ctx(&self) -> &NileCtx {
        &self.world.ctx
    }

    /// The script the stub replays: the real install transcript's chunks, then the exit.
    fn script(&self, code: i64, chunks: bool) -> std::path::PathBuf {
        self.script_with(code, chunks, None)
    }

    /// [`Stub::script`], and the record nile writes when the install ends, written by the child itself.
    fn script_with(&self, code: i64, chunks: bool, installed: Option<Value>) -> std::path::PathBuf {
        let list: Vec<Value> = if chunks {
            delivered_chunks(&self.case, 0)
                .into_iter()
                .map(|(pipe, text)| {
                    json!({
                        "pipe": if pipe == Pipe::Stdout { "stdout" } else { "stderr" },
                        "text": text,
                        "delayMs": 2,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        let path = self.tmp.path().join("script.json");
        let mut script = json!({ "chunks": list, "code": code });
        if let Some(installed) = installed {
            script["installed"] = installed;
        }
        std::fs::write(&path, script.to_string()).unwrap();
        path
    }

    fn host(&self, script: &std::path::Path, hang: bool) -> Value {
        let mut env = serde_json::Map::new();
        for key in ["PATH", "SystemRoot"] {
            if let Ok(value) = std::env::var(key) {
                env.insert(key.to_string(), json!(value));
            }
        }
        env.insert("NILE_STUB_SCRIPT".into(), json!(script.to_string_lossy()));
        env.insert(
            "NILE_STUB_RECORD".into(),
            json!(self.tmp.path().join("record.json").to_string_lossy()),
        );
        env.insert(
            "NILE_STUB_SPAWNS".into(),
            json!(self.spawns().to_string_lossy()),
        );
        if hang {
            env.insert("NILE_STUB_HANG".into(), json!("1"));
        }
        json!({ "env": env, "path": "" })
    }

    fn spawns(&self) -> std::path::PathBuf {
        self.tmp.path().join("spawns.txt")
    }

    fn spawned(&self) -> Vec<u32> {
        std::fs::read_to_string(self.spawns())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.trim().parse().ok())
            .collect()
    }

    fn args(&self, host: &Value) -> Vec<Value> {
        let path = self.world.roots.home.join("Games");
        vec![
            json!({ "appName": APP, "path": path.to_string_lossy(), "platformToInstall": "Windows" }),
            host.clone(),
        ]
    }

    /// What nile leaves behind when an install ends: its record of the game. The stub writes it at the end of its run, so the
    /// run, not a seed, is what records the install (WR-14).
    fn nile_record(&self) -> Value {
        let path = self.world.roots.home.join("Games").join(TITLE);
        json!([{ "id": APP, "version": "1.0.0", "path": path.to_string_lossy(), "size": 3268445776u64 }])
    }
}

async fn wait_for(what: &str, bound: Duration, condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < bound, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// The tracer: a real child prints the real install transcript and the install streams its progress to the renderer and the
/// install observer, answers done and records the game as installed. The child's whole output reaches the sink, and the
/// updates sent are exactly those a new parser makes from the pieces this run delivered, so a lost, extra or changed update
/// fails on any cut. It compares no frames with the recording (a pipe may merge the stub's writes), and it checks what pipe
/// merges keep ([`assert_cut_independent`]).
/// A current-thread runtime: the observer recording is the test thread's own.
#[tokio::test]
async fn the_real_install_transcript_reaches_the_sink_whole_and_streams_progress() {
    let mut stub = Stub::new(true);
    let pieces = Pieces::default();
    stub.world.ctx = stub.world.ctx.clone().with_runner(Arc::new(DrainProbe {
        real: CallRunnerSeam::new(stub.world.ctx.launch.clone()),
        pieces: Arc::clone(&pieces),
    }));
    let host = stub.host(&stub.script_with(0, true, Some(stub.nile_record())), false);
    // Nothing records the game before the run: the child has to write it.
    let _ = std::fs::remove_file(&stub.ctx().paths.installed_json);
    std::fs::create_dir_all(&stub.ctx().paths.nile_config).unwrap();

    let answer = dispatch("nile_install", &stub.args(&host), stub.ctx()).await;
    assert_eq!(answer, Ok(json!({ "status": "done" })));

    // The drain: every piece is on stderr and they join back to the whole transcript. A merge never changes the joined text,
    // so this holds for any cut, and it fails if delivery stops part way.
    let pieces = pieces.lock().unwrap().clone();
    assert!(pieces.iter().all(|(pipe, _)| *pipe == Pipe::Stderr));
    let heard: String = pieces.iter().map(|(_, text)| text.as_str()).collect();
    let printed: String = delivered_chunks(&stub.case, 0)
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    assert!(
        heard == printed,
        "the runner stopped delivering the child's output, or changed it: {} of {} bytes",
        heard.len(),
        printed.len()
    );

    // The argv nile got: the base path, the global worker count, the app.
    let record: Value = serde_json::from_str(
        &std::fs::read_to_string(stub.tmp.path().join("record.json")).unwrap(),
    )
    .unwrap();
    let home = stub.world.roots.home.join("Games");
    assert_eq!(
        record["argv"],
        json!([
            "install",
            "--base-path",
            home.to_string_lossy(),
            "--max-workers",
            "3",
            APP
        ])
    );

    // The renderer's updates and the install observer's payloads are the same, in order, and none is framed to the sidecar.
    let sent = stub.world.recorder.frontend_on("progressUpdate");
    let observed = stub
        .world
        .recorder
        .observed_progress
        .lock()
        .unwrap()
        .clone();
    assert!(!sent.is_empty(), "no progressUpdate reached the renderer");
    assert_eq!(
        sent, observed,
        "the observer's payloads follow the renderer's"
    );
    assert!(stub.world.recorder.sidecar_on("nileProgress").is_empty());
    assert_cut_independent(&sent);
    // The sink chain drops, adds or changes nothing: what the renderer got is what a new parser makes from the delivered pieces.
    let expected = parsed_updates(pieces.iter().map(|(_, text)| text.as_str()));
    let first_difference = (0..sent.len().max(expected.len()))
        .find(|&at| sent.get(at) != expected.get(at))
        .map_or_else(|| "none".to_string(), |at| at.to_string());
    assert!(
        sent == expected,
        "the progress updates the renderer got are not the parser's output over the delivered pieces: {} sent, {} expected, \
         first difference at index {first_difference}",
        sent.len(),
        expected.len()
    );
    println!(
        "install_stub: {} updates from a real child, in {} pipe pieces",
        sent.len(),
        pieces.len()
    );

    // The log and the state: the record the child wrote is what the install read.
    assert!(
        stub.ctx().paths.installed_json.exists(),
        "the run wrote nile's record"
    );
    let lines = stub.world.recorder.lines.lock().unwrap().clone();
    assert!(lines
        .iter()
        .any(|l| l.starts_with("INFO Nile: Progress for Caravan SandWitch: ")));
    assert_eq!(
        lines.last().map(String::as_str),
        Some(format!("INFO Nile: install end for {APP}: library says installed=true").as_str())
    );
    let entries: Vec<Value> = library::entries(stub.ctx())
        .iter()
        .map(|e| e.to_value())
        .collect();
    assert_eq!(entries[0]["is_installed"], true);
    assert_eq!(stub.spawned().len(), 1);
}

/// On any host: the stub test's checks hold on the recorded cut, on every single adjacent merge and on the whole transcript
/// as one piece, and the frame comparisons it no longer makes did not. Two comparisons are shown to break: reading chunks 2
/// and 3 together adds an update the recording lacks, and the whole transcript as one piece ends on a different update.
#[test]
fn the_stub_checks_hold_for_every_merge_of_the_transcript() {
    let chunks = delivered_chunks(&real_install_golden(), 0);
    assert!(chunks.iter().all(|(pipe, _)| *pipe == Pipe::Stderr));
    let texts: Vec<String> = chunks.into_iter().map(|(_, text)| text).collect();
    let updates = |pieces: &[String]| parsed_updates(pieces.iter().map(String::as_str));
    // The cut with pieces `at` and `at + 1` read as one.
    let merged = |at: usize| {
        let mut pieces = texts.clone();
        let next = pieces.remove(at + 1);
        pieces[at].push_str(&next);
        pieces
    };

    let recorded = updates(&texts);
    assert_cut_independent(&recorded);
    for at in 0..texts.len() - 1 {
        assert_cut_independent(&updates(&merged(at)));
    }
    let whole = updates(&[texts.concat()]);
    assert_cut_independent(&whole);
    assert_ne!(
        whole.last(),
        recorded.last(),
        "the whole transcript as one piece ends on the recording's last update"
    );

    // The CI case (run 50469773343): chunks 2 and 3 in one read give an extra all-zero first update.
    let ci = updates(&merged(2));
    assert_eq!(ci.len(), 167);
    assert_eq!(ci[0]["progress"]["percent"].as_f64(), Some(0.0));
    assert!(!recorded.contains(&ci[0]), "{}", ci[0]);
}

/// A child that exits 1 is the install's error, logged, and nothing is recorded as installed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_install_answers_error_and_records_nothing() {
    let stub = Stub::new(false);
    let host = stub.host(&stub.script(1, false), false);

    let answer = dispatch("nile_install", &stub.args(&host), stub.ctx()).await;
    assert_eq!(
        answer,
        Ok(json!({ "status": "error", "error": "Process exited with code 1" }))
    );
    let lines = stub.world.recorder.lines.lock().unwrap().clone();
    assert!(lines
        .iter()
        .any(|l| l == &format!("ERROR Nile: Failed to install {APP} Process exited with code 1")));
    assert!(library::installed_records(stub.ctx()).is_empty());
    assert!(stub.world.writes.seen.lock().unwrap().is_empty());
}

/// A held install: a second install of the app is refused in a fixed word, `nile_stop` ends the run under the app name, the
/// op answers `abort`, no state is written and the child is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_install_is_refused_twice_and_ended_by_stop_leaving_no_process() {
    let stub = Stub::new(false);
    let host = stub.host(&stub.script(0, false), true);
    let args = stub.args(&host);

    let first = dispatch("nile_install", &args, stub.ctx());
    let driver = async {
        wait_for("the stub to start", Duration::from_secs(30), || {
            !stub.spawned().is_empty()
        })
        .await;
        let pid = stub.spawned()[0];
        assert!(gamelib_proc::probe::is_alive(pid), "the stub is running");
        // A second install and an update of the same app are refused: the first holds the app's claim.
        let again = dispatch("nile_install", &args, stub.ctx()).await;
        assert_eq!(again, Err("nile_install:already-running".to_string()));
        let update = dispatch("nile_update", &[json!(APP), host.clone()], stub.ctx()).await;
        assert_eq!(update, Err("nile_update:already-running".to_string()));
        assert!(stop(stub.ctx(), APP), "a run was registered under the app");
        pid
    };
    let (answer, pid) = tokio::join!(first, driver);
    assert_eq!(answer, Ok(json!({ "status": "abort" })));
    wait_for("the child to be gone", Duration::from_secs(5), || {
        !gamelib_proc::probe::is_alive(pid)
    })
    .await;
    assert!(library::installed_records(stub.ctx()).is_empty());
    assert!(stub.world.writes.seen.lock().unwrap().is_empty());
    // With nothing running, a stop finds nothing.
    assert!(!stop(stub.ctx(), APP));
}

/// The arguments are decoded strictly: a flag-shaped app name, an empty path and an extra field are the fixed `bad-args`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bad_arguments_are_refused_before_any_run() {
    let stub = Stub::new(false);
    let host = stub.host(&stub.script(0, false), false);
    for args in [
        vec![json!({ "appName": "--x", "path": "/p" }), host.clone()],
        vec![json!({ "appName": APP, "path": "" }), host.clone()],
        vec![
            json!({ "appName": APP, "path": "/p", "extra": 1 }),
            host.clone(),
        ],
        vec![json!({ "appName": APP, "path": "/p" })],
    ] {
        assert_eq!(
            dispatch("nile_install", &args, stub.ctx()).await,
            Err("nile_install:bad-args".to_string()),
            "{args:?}"
        );
    }
    assert_eq!(
        dispatch("nile_stop", &[json!("a b")], stub.ctx()).await,
        Err("nile_stop:bad-args".to_string())
    );
    assert!(stub.spawned().is_empty(), "no run was started");
}
