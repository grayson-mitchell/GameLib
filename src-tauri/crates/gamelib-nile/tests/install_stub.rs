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
use gamelib_launch::runner::call_runner::{run_abort, ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_nile::ctx::NileCtx;
use gamelib_nile::dispatch;
#[cfg(unix)]
use gamelib_nile::game::before::RunBefore;
use gamelib_nile::game::install::{install, stop};
use gamelib_nile::game::InstallArgs;
use gamelib_nile::library;
use gamelib_nile::manifest::{encode, ManifestFile};
use gamelib_nile::parse::progress::{Action, ProgressParser};
use gamelib_nile::runner::{CallRunnerSeam, NileRunner, SeamFuture};
use gamelib_nile::testing::golden_cases;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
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
        Stub::on("linux", maxed)
    }

    /// [`Stub::new`] on a platform as the goldens spell it. The disk always has room unless a test says otherwise.
    fn on(platform: &str, maxed: bool) -> Stub {
        let golden = real_install_golden();
        let mut case = json!({
            "platform": platform,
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
            .with_runner(Arc::new(CallRunnerSeam::new(world.ctx.launch.clone())))
            .with_free_space(|_| Some(u64::MAX));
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
        // A run that records the game also leaves its files and manifest, so that it can be checked.
        if let Some(installed) = installed {
            script["installed"] = installed;
            script["manifest"] = manifest_key(&GAME);
            script["files"] = self.files_key(&GAME);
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

/// The details read the game page starts does not stand in the way of an uninstall (live check B4, 2027-01-01): one that
/// starts while nile still reads is run, and a second uninstall would still meet the first one's claim.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_uninstall_during_the_details_read_is_run() {
    let stub = Stub::new(false);
    stub.seed_left(&[], &[]);
    let script = stub.script(0, false);
    let hung = stub.host(&script, true);
    let info_args = [json!(APP), hung];
    let info = dispatch("nile_install_info", &info_args, stub.ctx());
    let driver = async {
        wait_for("the read to start", Duration::from_secs(30), || {
            !stub.spawned().is_empty()
        })
        .await;
        let pid = stub.spawned()[0];
        let host = stub.host(&script, false);
        let gone = dispatch("nile_uninstall", &[json!(APP), host], stub.ctx())
            .await
            .expect("the uninstall is not refused");
        assert!(
            gamelib_proc::probe::is_alive(pid),
            "the read still ran when the uninstall ended"
        );
        assert!(run_abort(
            &stub.ctx().launch,
            &format!("{APP}/install-info")
        ));
        gone
    };
    let (_, gone) = tokio::join!(info, driver);
    assert!(gone.get("error").is_none(), "{gone}");
    assert_eq!(stub.spawned().len(), 2, "nile's uninstall ran");
    assert!(!stub.says_installed());
}

/// The production seam, which hands a finished run back only when told to.
struct Gated {
    real: CallRunnerSeam,
    ended: Arc<tokio::sync::Notify>,
    go: Arc<tokio::sync::Notify>,
}

impl NileRunner for Gated {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            let result = self.real.run(args, host, sink).await;
            self.ended.notify_one();
            self.go.notified().await;
            result
        })
    }
}

/// A details read that began before an uninstall and ends after it keeps nothing: its answer says the game is installed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_details_read_that_outlives_an_uninstall_is_not_cached() {
    for uninstalled in [false, true] {
        let mut stub = Stub::new(false);
        stub.seed_left(&[], &[]);
        let (ended, go) = (Arc::default(), Arc::default());
        stub.world.ctx = stub.world.ctx.clone().with_runner(Arc::new(Gated {
            real: CallRunnerSeam::new(stub.world.ctx.launch.clone()),
            ended: Arc::clone(&ended),
            go: Arc::clone(&go),
        }));
        let script = stub.tmp.path().join("info.json");
        let size = json!({ "stdout": "{\"download_size\": 2048}" });
        std::fs::write(&script, size.to_string()).unwrap();
        let args = [json!(APP), stub.host(&script, false)];
        let info = dispatch("nile_install_info", &args, stub.ctx());
        let driver = async {
            ended.notified().await;
            if uninstalled {
                library::install_info::install_state(stub.ctx(), APP, false);
            }
            go.notify_one();
        };
        let (answer, ()) = tokio::join!(info, driver);
        assert_eq!(answer.unwrap()["manifest"]["download_size"], 2048);
        let kept = library::stores::cache(stub.ctx(), library::stores::NileCache::InstallInfo)
            .unwrap()
            .get_opt(APP);
        assert_eq!(kept.is_none(), uninstalled);
    }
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

// ---------------------------------------------------------------------------------------------------------
// What a run leaves on disk, checked against its manifest (quick 261228-8i2)
// ---------------------------------------------------------------------------------------------------------

/// A small game: two files, one in a folder.
const GAME: [(&str, &str); 2] = [("Game.exe", "the program"), ("data/a.pak", "the data")];
/// The same run with its second file lost.
const LOST: [(&str, &str); 1] = [("Game.exe", "the program")];
const OTHER_APP: &str = "amzn1.adg.product.other";
const DAMAGED_TEXT: &str = "some files are missing or incomplete";
const NOT_RECORDED: &str = "nile left no record of the game in its folder";

fn listed(path: &str, text: &str) -> ManifestFile {
    let sha256: [u8; 32] = Sha256::digest(text.as_bytes()).into();
    ManifestFile {
        path: path.to_string(),
        size: text.len() as u64,
        hash: sha256.to_vec(),
        sha256: Some(sha256),
    }
}

/// The `.raw` nile stores for a game of these files.
fn manifest_bytes(files: &[(&str, &str)]) -> Vec<u8> {
    let listed: Vec<ManifestFile> = files.iter().map(|(p, t)| listed(p, t)).collect();
    encode(&listed, true)
}

/// The stub's `manifest` key.
fn manifest_key(files: &[(&str, &str)]) -> Value {
    json!({ "app": APP, "bytes": manifest_bytes(files) })
}

/// Another game's record, which no run of this app may touch.
fn other_record() -> Value {
    json!({ "id": OTHER_APP, "version": "9", "path": "/elsewhere", "size": 1 })
}

/// What one scripted run prints and leaves behind.
struct Run {
    pieces: Vec<(Pipe, String)>,
    code: i64,
    /// The manifest nile stores; `None` writes none.
    manifest: Option<Vec<u8>>,
    /// The files that arrive, in the game's folder.
    files: Vec<(&'static str, &'static str)>,
    /// Whether nile writes its record of the game, and the version it records.
    record: bool,
    version: &'static str,
    /// The size in that record, where it differs from the one seeded (`nile verify` writes the newest version's).
    size: Option<u64>,
    hold: bool,
}

impl Stub {
    /// A run that ends well and leaves the whole of [`GAME`].
    fn whole(&self) -> Run {
        Run {
            pieces: delivered_chunks(&self.case, 0),
            code: 0,
            manifest: Some(manifest_bytes(&GAME)),
            files: GAME.to_vec(),
            record: true,
            version: "1.0.0",
            size: None,
            hold: false,
        }
    }

    fn folder(&self) -> PathBuf {
        self.world.roots.home.join("Games").join(TITLE)
    }

    fn file(&self, path: &str) -> PathBuf {
        path.split('/')
            .fold(self.folder(), |joined, part| joined.join(part))
    }

    fn files_key(&self, files: &[(&str, &str)]) -> Value {
        files
            .iter()
            .map(|(path, text)| json!({ "path": self.file(path).to_string_lossy(), "text": text }))
            .collect()
    }

    /// The script of one run, and the host that plays it.
    fn play(&self, run: &Run) -> Value {
        let chunks: Vec<Value> = run
            .pieces
            .iter()
            .map(|(pipe, text)| {
                let pipe = if *pipe == Pipe::Stdout {
                    "stdout"
                } else {
                    "stderr"
                };
                json!({ "pipe": pipe, "text": text })
            })
            .collect();
        let mut script = json!({
            "chunks": chunks,
            "code": run.code,
            "hold": run.hold,
            "files": self.files_key(&run.files),
        });
        if let Some(bytes) = &run.manifest {
            script["manifest"] = json!({ "app": APP, "bytes": bytes });
        }
        if run.record {
            script["installed"] = self.recorded(run.version);
            if let Some(size) = run.size {
                script["installed"][1]["size"] = json!(size);
            }
        }
        let path = self.tmp.path().join("script.json");
        std::fs::write(&path, script.to_string()).unwrap();
        self.host(&path, false)
    }

    /// Has the script that was just written also leave `text` in the file `path`.
    fn script_also_writes(&self, path: &std::path::Path, text: &str) {
        let script = self.tmp.path().join("script.json");
        let mut json: Value =
            serde_json::from_str(&std::fs::read_to_string(&script).unwrap()).unwrap();
        json["files"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "path": path.to_string_lossy(), "text": text }));
        std::fs::write(&script, json.to_string()).unwrap();
    }

    /// `installed.json` with the other game and this one at `version`.
    fn recorded(&self, version: &str) -> Value {
        let mut mine = self.nile_record()[0].clone();
        mine["version"] = json!(version);
        json!([other_record(), mine])
    }

    /// The state before an install: only the other game is recorded.
    fn seed_other(&self) {
        std::fs::create_dir_all(&self.ctx().paths.nile_config).unwrap();
        std::fs::write(
            &self.ctx().paths.installed_json,
            json!([other_record()]).to_string(),
        )
        .unwrap();
    }

    async fn install(&self, run: &Run) -> Value {
        let host = self.play(run);
        dispatch("nile_install", &self.args(&host), self.ctx())
            .await
            .expect("the install answers")
    }

    /// What nile would leave behind after a run, put there before it: the manifest, the records and the files.
    fn seed_left(&self, manifest: &[u8], files: &[(&str, &str)]) {
        let raw = self.ctx().paths.manifest(APP).unwrap();
        std::fs::create_dir_all(raw.parent().unwrap()).unwrap();
        std::fs::write(raw, manifest).unwrap();
        std::fs::write(
            &self.ctx().paths.installed_json,
            self.recorded("1.0.0").to_string(),
        )
        .unwrap();
        for (path, text) in files {
            let target = self.file(path);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(target, text).unwrap();
        }
    }

    /// The records of `installed.json` as the file holds them.
    fn records(&self) -> Value {
        let text = std::fs::read_to_string(&self.ctx().paths.installed_json).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn raw(&self) -> Option<Vec<u8>> {
        std::fs::read(self.ctx().paths.manifest(APP).unwrap()).ok()
    }

    fn lines(&self) -> Vec<String> {
        self.world.recorder.lines.lock().unwrap().clone()
    }

    fn says_installed(&self) -> bool {
        library::entries(self.ctx())
            .iter()
            .map(|e| e.to_value())
            .any(|e| e["app_name"] == APP && e["is_installed"] == true)
    }

    fn writes(&self) -> usize {
        settle(self.ctx());
        self.world.writes.seen.lock().unwrap().len()
    }
}

/// A scripted answer to how much space is free.
type FreeSpace = fn(&std::path::Path) -> Option<u64>;

fn failed(cause: &str) -> Value {
    json!({ "status": "error", "error": DAMAGED_TEXT, "cause": cause })
}

fn unconfirmed() -> Value {
    json!({ "status": "done", "unconfirmed": true })
}

/// The whole transcript with every piece that says the run is over left out.
fn without_complete(pieces: Vec<(Pipe, String)>) -> Vec<(Pipe, String)> {
    pieces
        .into_iter()
        .filter(|(_, text)| !text.contains("Download complete"))
        .collect()
}

/// The two lines nile ends a run with when it found nothing to download.
fn up_to_date() -> Vec<(Pipe, String)> {
    vec![
        (
            Pipe::Stderr,
            "INFO [DOWNLOAD]:\t Game is up to date\n".to_string(),
        ),
        (
            Pipe::Stderr,
            "INFO [CLI]:\t Download complete\n".to_string(),
        ),
    ]
}

/// The failed install's end: no record and no manifest of the game, the other game's record as it was, the files that did
/// arrive still there, and the library says not installed.
fn assert_forgotten(stub: &Stub) {
    assert_eq!(stub.records(), json!([other_record()]));
    assert_eq!(stub.raw(), None, "the manifest is removed");
    assert_eq!(
        std::fs::read_to_string(stub.file("Game.exe")).unwrap(),
        "the program",
        "no game file is deleted"
    );
    assert!(!stub.says_installed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_install_whose_files_are_all_there_is_done() {
    let stub = Stub::new(false);
    stub.seed_other();
    let run = stub.whole();
    assert_eq!(stub.install(&run).await, json!({ "status": "done" }));
    assert_eq!(stub.raw(), run.manifest);
    assert!(stub.says_installed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_install_that_lost_a_file_is_a_failed_install() {
    let stub = Stub::new(false);
    stub.seed_other();
    let run = Run {
        files: LOST.to_vec(),
        ..stub.whole()
    };
    assert_eq!(stub.install(&run).await, failed("incomplete"));
    assert_forgotten(&stub);
    assert_eq!(stub.spawned().len(), 1, "nile ran once");
    assert!(stub.lines().contains(&format!(
        "ERROR Nile: Failed to install {APP} {DAMAGED_TEXT}"
    )));
    assert_eq!(
        stub.world.recorder.frontend_on("refreshLibrary"),
        [json!("nile")]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_file_is_a_full_disk_only_when_almost_no_space_is_left() {
    const LIMIT: u64 = 64 * 1024 * 1024;
    assert_eq!(gamelib_nile::game::files::NO_SPACE_LEFT, LIMIT);
    let answers: [(FreeSpace, &str); 3] = [
        (|_| Some(64 * 1024 * 1024 - 1), "diskFull"),
        (|_| Some(64 * 1024 * 1024), "incomplete"),
        (|_| None, "incomplete"),
    ];
    for (free, cause) in answers {
        let mut stub = Stub::new(false);
        stub.world.ctx = stub.world.ctx.clone().with_free_space(free);
        stub.seed_other();
        let run = Run {
            files: LOST.to_vec(),
            ..stub.whole()
        };
        assert_eq!(stub.install(&run).await, failed(cause));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_download_nile_refused_for_space_is_a_full_disk_although_it_says_complete() {
    let stub = Stub::new(false);
    stub.seed_other();
    let run = Run {
        pieces: vec![
            (
                Pipe::Stderr,
                "ERROR [DOWNLOAD]:\t Not enough space available\n".to_string(),
            ),
            (
                Pipe::Stderr,
                "INFO [CLI]:\t Download complete\n".to_string(),
            ),
        ],
        manifest: None,
        files: Vec::new(),
        record: false,
        ..stub.whole()
    };
    assert_eq!(
        stub.install(&run).await,
        json!({ "status": "error", "error": "nile reported a failed download", "cause": "diskFull" })
    );
    assert_eq!(stub.records(), json!([other_record()]));
    assert_eq!(stub.writes(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn whole_files_without_nile_saying_it_ended_are_not_confirmed() {
    let stub = Stub::new(false);
    stub.seed_other();
    let run = stub.whole();
    let run = Run {
        pieces: without_complete(run.pieces.clone()),
        ..run
    };
    assert_eq!(stub.install(&run).await, unconfirmed());
    assert!(stub.says_installed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_run_that_cannot_be_checked_is_not_confirmed_and_says_so_once() {
    let outside = {
        let files = [listed("../outside", "x")];
        encode(&files, false)
    };
    for (what, manifest) in [
        ("no manifest", None),
        ("a broken manifest", Some(b"broken".to_vec())),
        ("a manifest naming a path outside", Some(outside)),
    ] {
        let stub = Stub::new(false);
        stub.seed_other();
        let run = Run {
            manifest,
            ..stub.whole()
        };
        assert_eq!(stub.install(&run).await, unconfirmed(), "{what}");
        let warning = format!("WARNING Nile: Installed {APP}, but its files could not be checked");
        let lines = stub.lines();
        assert_eq!(
            lines.iter().filter(|line| **line == warning).count(),
            1,
            "{what}: {lines:?}"
        );
    }
}

/// Without a record nothing is installed, whatever nile's exit status says. A full disk truncates `installed.json` as nile
/// writes it, and nile still exits 0: the other games get their records back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_install_that_left_no_readable_record_is_a_failed_install() {
    for (what, broken, free, cause) in [
        ("no record", None, u64::MAX, None),
        ("a truncated file", Some(""), 0, Some("diskFull")),
        ("a cut file", Some("[{"), u64::MAX, None),
    ] {
        let mut stub = Stub::new(false);
        let free: FreeSpace = if free == 0 {
            |_| Some(0)
        } else {
            |_| Some(u64::MAX)
        };
        stub.world.ctx = stub.world.ctx.clone().with_free_space(free);
        stub.seed_other();
        let run = Run {
            record: false,
            ..stub.whole()
        };
        let host = stub.play(&run);
        if let Some(text) = broken {
            stub.script_also_writes(&stub.ctx().paths.installed_json, text);
        }
        let answer = dispatch("nile_install", &stub.args(&host), stub.ctx())
            .await
            .expect("the install answers");
        assert_eq!(answer["status"], "error", "{what}: {answer}");
        assert_eq!(answer["error"], NOT_RECORDED, "{what}");
        assert_eq!(answer.get("cause").and_then(Value::as_str), cause, "{what}");
        assert_forgotten(&stub);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_nonzero_exit_after_nile_recorded_the_game_forgets_it() {
    let stub = Stub::new(false);
    stub.seed_other();
    let run = Run {
        code: 1,
        ..stub.whole()
    };
    assert_eq!(
        stub.install(&run).await,
        json!({ "status": "error", "error": "Process exited with code 1" })
    );
    assert_forgotten(&stub);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_run_that_left_no_record_and_no_manifest_writes_nothing() {
    let stub = Stub::new(false);
    stub.seed_other();
    let before = std::fs::read(&stub.ctx().paths.installed_json).unwrap();
    let run = Run {
        code: 1,
        manifest: None,
        record: false,
        ..stub.whole()
    };
    assert_eq!(stub.install(&run).await["status"], "error");
    assert_eq!(
        std::fs::read(&stub.ctx().paths.installed_json).unwrap(),
        before
    );
    assert_eq!(stub.writes(), 0);
    assert!(stub.world.recorder.frontend_on("refreshLibrary").is_empty());
    assert!(!stub.lines().iter().any(|line| line.contains("correct")));
}

/// A quit between nile's record and GameLib's check leaves the record and the manifest of a broken game, and the next run of
/// nile only says "up to date". The failed check must forget both, or the game stays broken and recorded for good.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_broken_game_recorded_before_the_run_is_forgotten_and_installs_again() {
    let stub = Stub::new(false);
    stub.seed_left(&manifest_bytes(&GAME), &LOST);

    let run = Run {
        pieces: up_to_date(),
        manifest: Some(manifest_bytes(&GAME)),
        files: Vec::new(),
        ..stub.whole()
    };
    assert_eq!(stub.install(&run).await, failed("incomplete"));
    assert_forgotten(&stub);

    assert_eq!(
        stub.install(&stub.whole()).await,
        json!({ "status": "done" })
    );
    assert!(stub.says_installed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_game_that_owns_a_patch_file_installs() {
    const MODDED: [(&str, &str); 2] = [("mod.pak", "a mod"), ("mod.pak.patch", "its patch")];
    let stub = Stub::new(false);
    stub.seed_other();
    let run = Run {
        manifest: Some(manifest_bytes(&MODDED)),
        files: MODDED.to_vec(),
        ..stub.whole()
    };
    assert_eq!(stub.install(&run).await, json!({ "status": "done" }));
}

/// An abort is read before anything is looked at: nile's record and manifest stay as the run left them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stopped_install_that_lost_a_file_writes_nothing() {
    let stub = Stub::new(false);
    stub.seed_other();
    let run = Run {
        files: LOST.to_vec(),
        hold: true,
        ..stub.whole()
    };
    let host = stub.play(&run);
    let args = stub.args(&host);
    let driver = async {
        wait_for(
            "the run to record the game",
            Duration::from_secs(30),
            || {
                std::fs::read_to_string(&stub.ctx().paths.installed_json)
                    .is_ok_and(|text| text.contains(APP))
            },
        )
        .await;
        assert!(stop(stub.ctx(), APP));
    };
    let (answer, ()) = tokio::join!(dispatch("nile_install", &args, stub.ctx()), driver);
    assert_eq!(answer, Ok(json!({ "status": "abort" })));
    assert_eq!(stub.records().as_array().map(Vec::len), Some(2));
    assert_eq!(stub.raw(), run.manifest);
    assert_eq!(stub.writes(), 0);
}

/// An `installed.json` that cannot be read after the run is put back from before it, without this game.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_record_file_broken_by_the_failed_run_is_written_again_without_the_game() {
    let stub = Stub::new(false);
    stub.seed_other();
    let broken = stub
        .ctx()
        .paths
        .installed_json
        .to_string_lossy()
        .into_owned();
    let run = Run {
        code: 1,
        record: false,
        ..stub.whole()
    };
    let host = stub.play(&run);
    // The stub breaks the file as its own `files` are written.
    let path = stub.tmp.path().join("script.json");
    let mut script: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    script["files"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "path": broken, "text": "[{ half" }));
    std::fs::write(&path, script.to_string()).unwrap();
    let answer = dispatch("nile_install", &stub.args(&host), stub.ctx()).await;
    assert_eq!(answer.unwrap()["status"], "error");
    assert_eq!(stub.records(), json!([other_record()]));
    assert_eq!(stub.raw(), None);
}

/// A Windows install: a lost file fails it before the setup, a whole one is set up, and a setup that cannot even start takes
/// the record out and keeps the manifest, so that Install again only runs the setup. The run is scripted: a Windows context
/// spells the stub's path as Windows does, which no other host can start.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn on_windows_the_files_are_checked_before_the_setup() {
    let program = "redist\\vc_redist.x64.exe";
    for (files, scripted, want, runs) in [
        (LOST.to_vec(), Some(0), failed("incomplete"), 0),
        (GAME.to_vec(), Some(0), json!({ "status": "done" }), 1),
        (
            GAME.to_vec(),
            None,
            json!({ "status": "error", "error": "post-install-spawn-failed" }),
            1,
        ),
    ] {
        let stub = Stub::on("win32", false);
        stub.seed_left(&manifest_bytes(&GAME), &files);
        std::fs::write(
            stub.file("fuel.json"),
            json!({ "PostInstall": [{ "Command": program, "Args": ["/q"] }] }).to_string(),
        )
        .unwrap();
        let spawns = Arc::new(Spawns::new(
            stub.world.recorder.clone(),
            scripted
                .map(|code| (program, vec![ps_exit(code)]))
                .into_iter()
                .collect(),
        ));
        let setup = ports(Arc::new(Steps::inert()), spawns.clone());
        let ctx = stub
            .ctx()
            .clone()
            .with_runner(ReplayRunner::new(vec![Reply::Transcript {
                chunks: up_to_date(),
                exit: Exit::Code(Some(0)),
                writes: Vec::new(),
            }]));
        let args: InstallArgs = serde_json::from_value(stub.args(&json!({}))[0].clone()).unwrap();
        let status = install(&ctx, &RunnerHost::default(), &args, &setup)
            .await
            .unwrap();
        assert_eq!(status.to_value(), want);
        assert_eq!(spawns.calls.lock().unwrap().len(), runs, "{want}");
        match want["status"].as_str() {
            Some("done") => assert!(stub.says_installed()),
            _ => {
                assert_eq!(stub.records(), json!([other_record()]), "{want}");
                assert_eq!(stub.raw().is_some(), runs == 1, "{want}");
                assert!(!stub.says_installed());
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// An update: judged by the files it changed (quick 261228-8i2)
// ---------------------------------------------------------------------------------------------------------

const OLD: [(&str, &str); 2] = [("settings.ini", "volume=1"), ("data.pak", "old data")];
const NEW: [(&str, &str); 3] = [
    ("settings.ini", "volume=1"),
    ("data.pak", "the new data"),
    ("new.pak", "a new file"),
];
/// What the update from [`OLD`] to [`NEW`] downloads.
const BROUGHT: [(&str, &str); 2] = [("data.pak", "the new data"), ("new.pak", "a new file")];

fn updated_but(why: &str) -> String {
    format!("WARNING Nile: Updated {APP}, but {why}")
}

const NOT_CHECKED: &str = "its files could not be checked";
const SIZES_DIFFER: &str = "not every file has its expected size";

impl Stub {
    /// The run of an update from [`OLD`] to [`NEW`] that ends well.
    fn update_run(&self) -> Run {
        Run {
            manifest: Some(manifest_bytes(&NEW)),
            files: BROUGHT.to_vec(),
            version: "2.0.0",
            ..self.whole()
        }
    }

    async fn update(&self, run: &Run) -> Value {
        let host = self.play(run);
        dispatch("nile_update", &[json!(APP), host], self.ctx())
            .await
            .expect("the update answers")
    }

    /// The `done` status updates sent to the renderer.
    fn done_updates(&self) -> usize {
        self.world
            .recorder
            .frontend_on("gameStatusUpdate")
            .iter()
            .filter(|update| update["status"] == "done")
            .count()
    }

    fn warnings(&self, line: &str) -> usize {
        self.lines().iter().filter(|l| *l == line).count()
    }

    fn whole_on_disk(&self, path: &str, text: &str) -> bool {
        std::fs::read_to_string(self.file(path)).is_ok_and(|found| found == text)
    }
}

/// An installed [`OLD`] game.
fn installed_old() -> Stub {
    let stub = Stub::new(false);
    stub.seed_left(&manifest_bytes(&OLD), &OLD);
    library::reload(stub.ctx());
    assert!(stub.says_installed(), "the seeded game is installed");
    stub
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_update_is_not_failed_by_a_file_it_did_not_change() {
    let stub = installed_old();
    std::fs::write(stub.file("settings.ini"), "volume=11, and a mod").unwrap();
    assert_eq!(
        stub.update(&stub.update_run()).await,
        json!({ "status": "done" })
    );
    assert_eq!(stub.records(), stub.recorded("2.0.0"));
    assert_eq!(stub.done_updates(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_update_leaves_the_old_record_and_manifest_and_every_file() {
    for (what, run_of) in [
        (
            "a lost file",
            (|stub: &Stub| Run {
                files: vec![BROUGHT[0]],
                ..stub.update_run()
            }) as fn(&Stub) -> Run,
        ),
        ("a nonzero exit", |stub| Run {
            code: 1,
            ..stub.update_run()
        }),
    ] {
        let stub = installed_old();
        let answer = stub.update(&run_of(&stub)).await;
        assert_eq!(answer["status"], "error", "{what}");
        if what == "a lost file" {
            assert_eq!(answer, failed("incomplete"));
        }
        assert_eq!(stub.records(), stub.recorded("1.0.0"), "{what}");
        assert_eq!(stub.raw(), Some(manifest_bytes(&OLD)), "{what}");
        assert!(stub.whole_on_disk("settings.ini", "volume=1"), "{what}");
        assert!(stub.whole_on_disk("data.pak", "the new data"), "{what}");
        assert_eq!(stub.done_updates(), 0, "{what}");
        assert!(stub.says_installed(), "{what}");
    }
}

/// nile looks the installed folder up by the wrong id, so without `--path` it updates its default folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_update_names_the_folder_of_the_game() {
    let stub = installed_old();
    stub.update(&stub.update_run()).await;
    let record = std::fs::read_to_string(stub.tmp.path().join("record.json")).unwrap();
    let record: Value = serde_json::from_str(&record).unwrap();
    assert_eq!(
        record["argv"],
        json!(["update", "--path", stub.folder().to_string_lossy(), APP])
    );
}

/// An update that left its files and its record elsewhere, or no readable record, did not update this game.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_update_recorded_in_another_folder_or_nowhere_is_a_failed_update() {
    for what in ["another folder", "no record", "a truncated file"] {
        let stub = installed_old();
        let elsewhere = stub.world.roots.home.join("elsewhere");
        let host = stub.play(&Run {
            record: false,
            ..stub.update_run()
        });
        let mut moved = stub.recorded("2.0.0");
        moved[1]["path"] = json!(elsewhere.to_string_lossy());
        let text = match what {
            "another folder" => moved.to_string(),
            "no record" => json!([other_record()]).to_string(),
            _ => String::new(),
        };
        stub.script_also_writes(&stub.ctx().paths.installed_json, &text);
        for (path, text) in BROUGHT {
            stub.script_also_writes(&elsewhere.join(path), text);
        }
        let answer = dispatch("nile_update", &[json!(APP), host], stub.ctx())
            .await
            .expect("the update answers");
        assert_eq!(
            answer,
            json!({ "status": "error", "error": NOT_RECORDED }),
            "{what}"
        );
        assert_eq!(stub.done_updates(), 0, "{what}");
        assert_eq!(stub.raw(), Some(manifest_bytes(&OLD)), "{what}");
        let records = stub.records();
        let records = records.as_array().unwrap();
        assert_eq!(records.len(), 2, "{what}");
        for record in stub.recorded("1.0.0").as_array().unwrap() {
            assert!(records.contains(record), "{what}: {records:?}");
        }
        assert!(stub.says_installed(), "{what}");
    }
}

/// Into a folder that is gone an update would bring only the changed files, and all of them would be there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_update_of_a_game_whose_folder_is_gone_runs_nothing() {
    for what in ["the folder is gone", "no record"] {
        let stub = installed_old();
        if what == "no record" {
            stub.seed_other();
        } else {
            std::fs::remove_dir_all(stub.folder()).unwrap();
        }
        let records = stub.records();
        let answer = stub.update(&stub.update_run()).await;
        assert_eq!(
            answer,
            json!({ "status": "error", "error": format!("Could not find install path for {APP}") }),
            "{what}"
        );
        assert!(stub.spawned().is_empty(), "{what}: nile was run");
        assert_eq!(stub.records(), records, "{what}");
        assert_eq!(stub.raw(), Some(manifest_bytes(&OLD)), "{what}");
    }
}

/// With no manifest from before (a put-back that a stop cut short leaves this), every file of the new one is checked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_old_manifest_every_file_is_checked() {
    let stub = installed_old();
    std::fs::remove_file(stub.ctx().paths.manifest(APP).unwrap()).unwrap();
    std::fs::remove_file(stub.file("settings.ini")).unwrap();
    assert_eq!(stub.update(&stub.update_run()).await, failed("incomplete"));
    assert_eq!(stub.records(), stub.recorded("1.0.0"));
    assert_eq!(stub.raw(), None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_an_unreadable_old_manifest_nobody_can_say_what_changed() {
    let stub = installed_old();
    std::fs::write(stub.ctx().paths.manifest(APP).unwrap(), "broken").unwrap();
    assert_eq!(stub.update(&stub.update_run()).await, unconfirmed());
    assert_eq!(stub.records(), stub.recorded("2.0.0"));
    assert_eq!(stub.warnings(&updated_but(NOT_CHECKED)), 1);
    assert_eq!(stub.done_updates(), 1);
}

/// nile finds nothing to download, so nothing the update changed can be named: the sizes of all files are checked, and a
/// file that differs is no failure, since an edited one and a lost one look the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_update_that_changes_nothing_checks_every_size_and_never_fails() {
    for (what, seeded_version, damage, want) in [
        ("a current game", "2.0.0", None, json!({ "status": "done" })),
        (
            "a quit after nile's record, a file missing",
            "2.0.0",
            Some(("new.pak", None)),
            unconfirmed(),
        ),
        (
            "an edited settings file",
            "2.0.0",
            Some(("settings.ini", Some("volume=11"))),
            unconfirmed(),
        ),
        (
            "a kill inside nile's own ending",
            "1.0.0",
            Some(("new.pak", None)),
            unconfirmed(),
        ),
    ] {
        let stub = Stub::new(false);
        stub.seed_left(&manifest_bytes(&NEW), &NEW);
        std::fs::write(
            &stub.ctx().paths.installed_json,
            stub.recorded(seeded_version).to_string(),
        )
        .unwrap();
        match damage {
            Some((path, Some(text))) => std::fs::write(stub.file(path), text).unwrap(),
            Some((path, None)) => std::fs::remove_file(stub.file(path)).unwrap(),
            None => {}
        }
        let run = Run {
            pieces: up_to_date(),
            files: Vec::new(),
            ..stub.update_run()
        };
        assert_eq!(stub.update(&run).await, want, "{what}");
        assert_eq!(stub.records(), stub.recorded("2.0.0"), "{what}");
        assert_eq!(stub.raw(), run.manifest, "{what}");
        assert_eq!(
            stub.warnings(&updated_but(SIZES_DIFFER)),
            usize::from(damage.is_some()),
            "{what}"
        );
        assert_eq!(stub.done_updates(), 1, "{what}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stopped_update_leaves_what_the_run_left() {
    let stub = installed_old();
    let run = Run {
        files: vec![BROUGHT[0]],
        hold: true,
        ..stub.update_run()
    };
    let args = [json!(APP), stub.play(&run)];
    let driver = async {
        wait_for(
            "the run to record the game",
            Duration::from_secs(30),
            || {
                std::fs::read_to_string(&stub.ctx().paths.installed_json)
                    .is_ok_and(|text| text.contains("2.0.0"))
            },
        )
        .await;
        assert!(stop(stub.ctx(), APP));
    };
    let (answer, ()) = tokio::join!(dispatch("nile_update", &args, stub.ctx()), driver);
    assert_eq!(answer, Ok(json!({ "status": "abort" })));
    assert_eq!(stub.records(), stub.recorded("2.0.0"));
    assert_eq!(stub.raw(), run.manifest);
}

/// The order a failed update is put back in, seen by making one step fail at a time: the new manifest goes first, then the
/// old record is written, and the old manifest comes last. A stop in between leaves an old record without a manifest, and
/// nile then takes every file again; the other order could leave old files with the new manifest, which reads as up to date.
#[cfg(unix)]
#[test]
fn the_new_manifest_goes_before_the_old_record_and_the_old_manifest_comes_last() {
    use std::os::unix::fs::PermissionsExt;
    let close = |path: &std::path::Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let old = manifest_bytes(&OLD);
    let new = manifest_bytes(&NEW);
    for (what, closed, raw_after, version_after) in [
        ("every step", None, Some(old.clone()), "1.0.0"),
        ("the record cannot be written", Some(false), None, "2.0.0"),
        (
            "the manifest cannot be removed",
            Some(true),
            Some(new.clone()),
            "2.0.0",
        ),
    ] {
        let stub = installed_old();
        let before = RunBefore::read(stub.ctx(), APP);
        let raw = stub.ctx().paths.manifest(APP).unwrap();
        std::fs::write(&raw, &new).unwrap();
        std::fs::write(
            &stub.ctx().paths.installed_json,
            stub.recorded("2.0.0").to_string(),
        )
        .unwrap();
        // The record is replaced through a new file beside it, the manifest lives in a folder of its own.
        let folder = closed.map(|manifests| {
            if manifests {
                raw.parent().unwrap().to_path_buf()
            } else {
                stub.ctx().paths.nile_config.clone()
            }
        });
        if let Some(folder) = &folder {
            close(folder, 0o500);
        }
        before.put_back(stub.ctx());
        if let Some(folder) = &folder {
            close(folder, 0o700);
        }
        assert_eq!(stub.raw(), raw_after, "{what}");
        assert_eq!(stub.records(), stub.recorded(version_after), "{what}");
        let gave_up = format!("ERROR Nile: Could not correct the installed record of {APP}");
        assert_eq!(
            stub.warnings(&gave_up),
            usize::from(closed.is_some()),
            "{what}"
        );
    }
}

// ---------------------------------------------------------------------------------------------------------
// Verify: the contents of every file, against the installed version's manifest (quick 261228-8i2)
// ---------------------------------------------------------------------------------------------------------

/// The manifest of a newer version, which `nile verify` stores in place of the installed one.
const NEWER: [(&str, &str); 1] = [("newer.pak", "a newer version")];

/// An installed [`GAME`], as the library knows it.
fn installed_game() -> Stub {
    let stub = Stub::new(false);
    stub.seed_left(&manifest_bytes(&GAME), &GAME);
    library::reload(stub.ctx());
    stub
}

impl Stub {
    /// The run of `nile verify` that brings `files`, and stores the newest manifest and size as nile does.
    fn verify_run(&self, files: &[(&'static str, &'static str)]) -> Run {
        Run {
            pieces: vec![(
                Pipe::Stderr,
                "INFO [CLI]:\t Download complete\n".to_string(),
            )],
            manifest: Some(manifest_bytes(&NEWER)),
            files: files.to_vec(),
            size: Some(15),
            ..self.whole()
        }
    }

    async fn verify(&self, run: &Run) -> Value {
        let host = self.play(run);
        dispatch("nile_repair", &[json!(APP), host], self.ctx())
            .await
            .expect("the verify answers")
    }

    /// The bytes of the record file and of the manifest.
    fn kept(&self) -> (Vec<u8>, Option<Vec<u8>>) {
        (
            std::fs::read(&self.ctx().paths.installed_json).unwrap(),
            self.raw(),
        )
    }
}

fn aborted() -> Value {
    json!({ "stdout": "", "stderr": "", "abort": true })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_verify_of_a_whole_game_reads_it_and_runs_nothing() {
    let stub = installed_game();
    let before = stub.kept();
    let writes = stub.writes();
    assert_eq!(
        stub.verify(&stub.verify_run(&[])).await,
        json!({ "stdout": "", "stderr": "", "check": { "damaged": 0, "left": 0 } })
    );
    assert!(stub.spawned().is_empty(), "nile was not started");
    assert_eq!(stub.kept(), before);
    assert_eq!(stub.writes(), writes);
    assert!(stub
        .lines()
        .contains(&format!("INFO Nile: All files of {APP} match")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_verify_says_how_many_files_were_damaged_and_how_many_still_are() {
    for (repaired, left) in [(GAME.to_vec(), 0), (LOST.to_vec(), 1)] {
        let stub = installed_game();
        // The right size and one other byte, and a missing file.
        std::fs::write(stub.file("Game.exe"), "the progrem").unwrap();
        std::fs::remove_file(stub.file("data/a.pak")).unwrap();
        let before = stub.kept();
        let answer = stub.verify(&stub.verify_run(&repaired)).await;
        assert_eq!(answer["check"], json!({ "damaged": 2, "left": left }));
        for field in ["stdout", "stderr", "fullCommand"] {
            assert!(answer[field].is_string(), "{field}: {answer}");
        }
        assert_eq!(stub.spawned().len(), 1);
        assert_eq!(stub.kept(), before, "the installed version's are back");
    }
}

/// nile wants room for the whole installed version, whatever is damaged.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_verify_without_the_space_says_how_much_the_whole_installed_game_needs() {
    let whole: usize = GAME.iter().map(|(_, text)| text.len()).sum();
    for (line, needed) in [
        (
            "ERROR [DOWNLOAD]:\t Not enough space available\n",
            json!(whole),
        ),
        ("", Value::Null),
    ] {
        let stub = installed_game();
        std::fs::remove_file(stub.file("data/a.pak")).unwrap();
        let mut run = stub.verify_run(&[]);
        run.pieces.insert(0, (Pipe::Stderr, line.to_string()));
        let answer = stub.verify(&run).await;
        assert_eq!(answer["neededBytes"], needed, "{line}");
        assert_eq!(answer["check"], json!({ "damaged": 1, "left": 1 }));
    }

    // Without a manifest the size is not known.
    let stub = installed_game();
    std::fs::remove_file(stub.ctx().paths.manifest(APP).unwrap()).unwrap();
    let mut run = stub.verify_run(&[]);
    run.manifest = None;
    run.pieces.insert(
        0,
        (
            Pipe::Stderr,
            "ERROR [DOWNLOAD]:\t Not enough space available\n".to_string(),
        ),
    );
    let answer = stub.verify(&run).await;
    assert!(answer.get("neededBytes").is_none(), "{answer}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_verify_run_that_failed_puts_the_manifest_and_record_back_and_counts_nothing() {
    let stub = installed_game();
    std::fs::remove_file(stub.file("data/a.pak")).unwrap();
    let before = stub.kept();
    let run = Run {
        code: 1,
        ..stub.verify_run(&[])
    };
    let answer = stub.verify(&run).await;
    assert_eq!(answer["error"], "Process exited with code 1");
    assert!(answer.get("check").is_none(), "{answer}");
    assert_eq!(stub.kept(), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_verify_run_that_was_stopped_puts_them_back_too() {
    let stub = installed_game();
    std::fs::remove_file(stub.file("data/a.pak")).unwrap();
    let before = stub.kept();
    let run = Run {
        hold: true,
        ..stub.verify_run(&[])
    };
    let args = [json!(APP), stub.play(&run)];
    let newer = run.manifest.clone();
    let driver = async {
        wait_for(
            "the run to store its manifest",
            Duration::from_secs(30),
            || stub.raw() == newer,
        )
        .await;
        wait_for("its record", Duration::from_secs(30), || {
            stub.kept().0 != before.0
        })
        .await;
        assert!(stop(stub.ctx(), APP));
    };
    let (answer, ()) = tokio::join!(dispatch("nile_repair", &args, stub.ctx()), driver);
    assert_eq!(answer, Ok(aborted()));
    assert_eq!(stub.kept(), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_verify_with_nothing_to_compare_with_runs_nile_and_counts_nothing() {
    let shake = encode(
        &[
            listed("Game.exe", "the program"),
            ManifestFile {
                hash: vec![1; 16],
                sha256: None,
                ..listed("data/a.pak", "the data")
            },
        ],
        true,
    );
    for (what, manifest) in [
        ("no manifest", None),
        ("a broken manifest", Some(b"broken".to_vec())),
        ("a hash that is not sha256", Some(shake)),
    ] {
        let stub = installed_game();
        let raw = stub.ctx().paths.manifest(APP).unwrap();
        match &manifest {
            Some(bytes) => std::fs::write(&raw, bytes).unwrap(),
            None => std::fs::remove_file(&raw).unwrap(),
        }
        let run = Run {
            manifest: manifest.is_some().then(|| manifest_bytes(&NEWER)),
            ..stub.verify_run(&[])
        };
        let answer = stub.verify(&run).await;
        assert!(answer.get("check").is_none(), "{what}: {answer}");
        assert!(answer.get("error").is_none(), "{what}: {answer}");
        assert_eq!(stub.spawned().len(), 1, "{what}");
        assert_eq!(stub.raw(), manifest, "{what}");
    }
}

/// A game of one file so large that reading it takes much longer than these tests allow for ending it. The file is sparse.
fn big_game() -> Stub {
    const BIG: u64 = 1 << 30;
    let stub = Stub::new(false);
    let manifest = encode(
        &[ManifestFile {
            size: BIG,
            ..listed("big.pak", "")
        }],
        false,
    );
    stub.seed_left(&manifest, &[]);
    std::fs::create_dir_all(stub.folder()).unwrap();
    std::fs::File::create(stub.file("big.pak"))
        .and_then(|file| file.set_len(BIG))
        .unwrap();
    library::reload(stub.ctx());
    stub
}

/// How soon a reading must be over once it is told to stop.
const AT_ONCE: Duration = Duration::from_secs(2);
/// How long a Verify is given to get into the reading.
const INTO_THE_READING: Duration = Duration::from_millis(300);

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_ends_a_verify_that_is_reading() {
    let stub = big_game();
    assert!(!stop(stub.ctx(), APP), "nothing is on");
    let before = stub.kept();
    let writes = stub.writes();
    let args = [json!(APP), stub.play(&stub.verify_run(&[]))];
    let driver = async {
        tokio::time::sleep(INTO_THE_READING).await;
        assert!(stop(stub.ctx(), APP), "a Verify is on");
        Instant::now()
    };
    let (answer, stopped) = tokio::join!(dispatch("nile_repair", &args, stub.ctx()), driver);
    assert!(stopped.elapsed() < AT_ONCE, "{:?}", stopped.elapsed());
    assert_eq!(answer, Ok(aborted()));
    assert!(stub.spawned().is_empty(), "nile was not started");
    assert_eq!(stub.kept(), before);
    assert_eq!(stub.writes(), writes);
    assert!(!stop(stub.ctx(), APP), "nothing is on any more");

    stub.seed_left(&manifest_bytes(&GAME), &GAME);
    let answer = stub.verify(&stub.verify_run(&[])).await;
    assert_eq!(answer["check"], json!({ "damaged": 0, "left": 0 }));
}

/// A quit drops the op, and with it the registrant, at once. The thread that reads is a blocking task of the runtime, so
/// dropping the runtime waits for it: a thread that read on would make that take as long as the whole file.
#[test]
fn a_shutdown_ends_a_verify_that_is_reading() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let stub = big_game();
    let args = [json!(APP), stub.play(&stub.verify_run(&[]))];
    let shutdown = stub.world.shutdown.clone();
    runtime.block_on(async {
        let driver = async {
            tokio::time::sleep(INTO_THE_READING).await;
            assert!(shutdown.held().contains(&"nile"), "the op is on");
            shutdown.token().cancel();
            Instant::now()
        };
        let (answer, cancelled) = tokio::join!(dispatch("nile_repair", &args, stub.ctx()), driver);
        assert_eq!(answer, Err("nile_repair:shutdown".to_string()));
        assert!(cancelled.elapsed() < AT_ONCE);
        assert!(!shutdown.held().contains(&"nile"), "no registrant is left");
    });
    let started = Instant::now();
    drop(runtime);
    assert!(started.elapsed() < AT_ONCE, "{:?}", started.elapsed());
    assert!(stub.spawned().is_empty(), "nile was not started");
}
