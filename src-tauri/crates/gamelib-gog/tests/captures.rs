//! The committed gogdl transcripts replayed through the stub (Phase 92-05, D-05, D-13): every transcript case under
//! `tests/fixtures/transcripts` is run through the `gamelib-gog-stub` binary by the production runner
//! (`call_runner`, `RunnerName::Gog`, a gamelib-proc Helper) under a `FakeHome`. For each case:
//!
//! - each pipe's text, as the runner's observer saw it, equals the case's joined chunks of that pipe;
//! - the exit equals `meta.exit.code` (a recorded signal is an errored run);
//! - `meta.gogdlVersion` and `meta.source` are carried.
//!
//! Every `<id>--win32` and `<id>--linux` twin is labelled `synthetic`, names the real case it was made from and is
//! owed a live capture on its OS (D-15). Every case under `recorded/real` loads in `Replay::from_case`, is GET only,
//! and replays: each recorded request is sent through the `Replay` and every exchange is consumed.
//!
//! Every file under `tests/fixtures/layouts` (92-07) parses, holds relative paths with no `..`, and its `after` list has
//! no `install` or `support` entry and no entry for the title's gogdl manifest.
//!
//! The case count floor below equals the committed transcript `MANIFEST.json`, so editing the JSON alone cannot
//! lower the bar, and the replay check is proved able to fail on a tempdir copy of `version` with one changed byte.
//! Pipes may coalesce chunks on the reading side, so this asserts on a stream's text, never on chunk boundaries.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::clock::SystemClock;
use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_gog::http::{Http, Replay, Request};
use gamelib_gog::testing::{
    assert_floor, fixtures_root, list_transcript_ids, load_transcript, load_transcript_named,
    manifest_of, Pipe as TestPipe, Transcript,
};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    call_runner, EnvList, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_launch::runner::RunnerName;
use gamelib_proc::SpecProcRunner;
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::Value;

/// The count of transcript cases this file replays; the committed `MANIFEST.json` must equal it.
const TRANSCRIPT_FLOOR: usize = 60;
/// The twin cases among them: every real case has a `--win32` and a `--linux` twin (D-15).
const TWIN_FLOOR: usize = 40;
/// The count of recorded exchange cases under `recorded/real` this file replays.
const RECORDED_FLOOR: usize = 2;

const STUB: &str = env!("CARGO_BIN_EXE_gamelib-gog-stub");

/// A `LaunchCtx` rooted in `root`, built the way `gamelib-launch-cli` builds one: nothing reads the real profile.
fn launch_ctx(root: &Path) -> Arc<LaunchCtx> {
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            EnginePlatform::Linux,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.to_path_buf(),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        )
        .with_proc(Arc::new(SpecProcRunner)),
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
        InfoPlatform::Linux,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.to_path_buf(),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Records what the observer sees, per pipe.
#[derive(Default)]
struct Recorder {
    chunks: Mutex<Vec<(Pipe, String)>>,
}

impl Recorder {
    fn text(&self, pipe: Pipe) -> String {
        lock(&self.chunks)
            .iter()
            .filter(|(p, _)| *p == pipe)
            .map(|(_, t)| t.as_str())
            .collect()
    }
}

impl OutputSink for Recorder {
    fn chunk(&self, pipe: Pipe, text: &str) {
        lock(&self.chunks).push((pipe, text.to_string()));
    }
}

fn host(home: &FakeHome) -> RunnerHost {
    let mut env: BTreeMap<String, String> = home
        .env()
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
        .collect();
    // What a child needs to start at all; nothing of the real profile.
    for key in ["PATH", "SystemRoot"] {
        if let Ok(value) = std::env::var(key) {
            env.insert(key.to_string(), value);
        }
    }
    RunnerHost {
        env,
        path: String::new(),
    }
}

fn call_args(case: &Path, config: &Path, abort_id: &str) -> RunnerCallArgs {
    let env = [
        ("GAMELIB_GOG_STUB_CASE", case),
        ("GOGDL_CONFIG_PATH", config),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
    .collect();
    RunnerCallArgs {
        stream_id: String::new(),
        command_parts: vec!["--version".into()],
        runner: RunnerProps {
            name: RunnerName::Gog,
            bin: STUB.into(),
            dir: None,
            log_prefix: "Gog".into(),
        },
        env: EnvList(env),
        wrappers: Vec::new(),
        log_message_prefix: None,
        log_targets: Vec::new(),
        log_sanitizer: None,
        abort_id: Some(abort_id.into()),
        track_key: None,
        cwd: None,
        skip_error_handler: true,
        observe: true,
        spawn_class: SpawnClassArg::Helper,
        game_program: None,
    }
}

/// Replays the case directory `dir` through the stub and compares what the runner saw with `expected` (the
/// transcript the answer must equal). Errors, naming the case and what differed, never a value.
async fn replay_matches(dir: &Path, expected: &Transcript) -> Result<(), String> {
    let id = &expected.case_id;
    let home = FakeHome::new("gog-captures-");
    let ctx = launch_ctx(home.root());
    let sink = Arc::new(Recorder::default());
    let config = home.root().join("gogdlConfig");
    let result = call_runner(
        &ctx,
        call_args(dir, &config, &format!("captures-{id}")),
        &host(&home),
        sink.clone(),
    )
    .await;

    for (pipe, label) in [(Pipe::Stdout, "stdout"), (Pipe::Stderr, "stderr")] {
        let want = expected.pipe_text(match pipe {
            Pipe::Stdout => TestPipe::Stdout,
            Pipe::Stderr => TestPipe::Stderr,
        });
        if sink.text(pipe) != want {
            return Err(format!(
                "{id}: the replayed {label} differs from the chunks"
            ));
        }
    }
    let exit = &expected.meta["exit"];
    match exit["code"].as_i64() {
        Some(0) => {
            if result.error.is_some() {
                return Err(format!("{id}: a zero exit replayed as an error"));
            }
        }
        Some(code) => {
            let want = format!("Process exited with code {code}");
            if result.error.as_deref() != Some(want.as_str()) {
                return Err(format!("{id}: the exit is not code {code}"));
            }
        }
        None => {
            if exit["signal"].is_null() || result.error.is_none() {
                return Err(format!("{id}: a recorded signal replayed as a clean exit"));
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn every_transcript_replays_through_the_stub() {
    let ids = list_transcript_ids();
    // The corpus floor equals the committed manifest: the JSON alone cannot lower the bar.
    let (count, floor) = manifest_of(&fixtures_root().join("transcripts"));
    assert_eq!(count, TRANSCRIPT_FLOOR, "the MANIFEST count");
    assert_eq!(floor, TRANSCRIPT_FLOOR, "the MANIFEST floor");
    assert_eq!(ids.len(), TRANSCRIPT_FLOOR, "the transcript directories");

    let mut compared = 0;
    for id in &ids {
        let transcript = load_transcript_named(id);
        assert!(
            transcript.gogdl_version().is_some_and(|v| !v.is_empty()),
            "{id}: no gogdlVersion"
        );
        assert!(
            matches!(
                transcript.meta["source"].as_str(),
                Some("real" | "synthetic")
            ),
            "{id}: source is {}",
            transcript.meta["source"]
        );
        let dir = fixtures_root().join("transcripts").join(id);
        if let Err(message) = replay_matches(&dir, &transcript).await {
            panic!("{message}");
        }
        compared += 1;
    }
    assert_floor("transcripts", compared, TRANSCRIPT_FLOOR);
}

#[tokio::test]
async fn the_replay_check_rejects_a_case_with_one_changed_byte() {
    let original = load_transcript_named("version");
    let tmp = tempfile::tempdir().unwrap();
    let copy = tmp.path().join("version");
    std::fs::create_dir_all(&copy).unwrap();
    for name in ["chunks.json", "meta.json"] {
        std::fs::copy(
            fixtures_root().join("transcripts/version").join(name),
            copy.join(name),
        )
        .unwrap();
    }
    // The untouched copy passes, so the rejection below is the changed byte and not the copy.
    assert_eq!(replay_matches(&copy, &original).await, Ok(()));

    let chunks = std::fs::read_to_string(copy.join("chunks.json")).unwrap();
    // Change one digit of the recorded text.
    let changed = chunks.replacen("1.3.0", "1.3.1", 1);
    assert_ne!(chunks, changed);
    assert_eq!(chunks.len(), changed.len());
    std::fs::write(copy.join("chunks.json"), changed).unwrap();
    // The copy loads as a valid case, and the replay is compared with the committed original.
    let mutated = load_transcript(&copy);
    assert_ne!(mutated.text(), original.text());
    let rejected = replay_matches(&copy, &original).await;
    assert_eq!(
        rejected,
        Err("version: the replayed stdout differs from the chunks".to_string())
    );
}

#[test]
fn every_twin_is_labelled_synthetic_and_names_its_real_case() {
    let ids = list_transcript_ids();
    let mut twins = 0;
    for id in &ids {
        let transcript = load_transcript_named(id);
        let Some((real, os)) = id.split_once("--") else {
            // A case without a twin suffix is a real capture, or (92-07) a synthetic one that says why and is
            // owed a live capture.
            match transcript.meta["source"].as_str() {
                Some("real") => {}
                Some("synthetic") => {
                    assert_eq!(transcript.meta["owedLive"], true, "{id}: not owed live");
                    assert!(
                        transcript.meta["basis"]
                            .as_str()
                            .is_some_and(|b| !b.is_empty()),
                        "{id}: a synthetic case names no basis"
                    );
                }
                other => panic!("{id}: source is {other:?}"),
            }
            continue;
        };
        twins += 1;
        assert!(["win32", "linux"].contains(&os), "{id}: unknown OS {os}");
        assert!(
            ids.iter().any(|other| other == real),
            "{id}: no case {real}"
        );
        let meta = &transcript.meta;
        assert_eq!(meta["source"], "synthetic", "{id}");
        assert_eq!(meta["twinOf"], real, "{id}");
        assert_eq!(meta["platform"], os, "{id}");
        assert_eq!(meta["owedLive"], true, "{id}");
        // A twin changes paths only: its parser counts are the real case's.
        let original = load_transcript_named(real);
        assert_eq!(
            meta["parserMatchCounts"], original.meta["parserMatchCounts"],
            "{id}: the twin's parser counts differ"
        );
    }
    assert_floor("twins", twins, TWIN_FLOOR);
}

fn pairs(headers: &Value) -> Vec<(String, String)> {
    headers
        .as_object()
        .map(|map| {
            map.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn every_recorded_case_loads_is_get_only_and_replays() {
    let root = fixtures_root().join("recorded").join("real");
    let mut dirs: Vec<_> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", root.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();

    let mut compared = 0;
    for dir in &dirs {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let replay = Replay::from_case(dir).unwrap_or_else(|e| panic!("{name}: {e}"));
        let text = std::fs::read_to_string(dir.join("exchanges.json")).unwrap();
        let list: Value = serde_json::from_str(&text).unwrap();
        let exchanges = list.as_array().expect("exchanges.json is a list");
        assert!(!exchanges.is_empty(), "{name}: no exchanges");
        let meta: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("meta.json")).unwrap()).unwrap();
        assert_eq!(meta["source"], "real", "{name}");

        for exchange in exchanges {
            let request = &exchange["request"];
            assert_eq!(
                request["method"], "GET",
                "{name}: a recorded request is not a GET"
            );
            let mut send = Request::get(
                request["url"].as_str().expect("a url"),
                Duration::from_secs(5),
            );
            send.headers = pairs(&request["headers"]);
            let response = replay
                .send(send)
                .await
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_eq!(
                u64::from(response.status),
                exchange["response"]["status"].as_u64().unwrap(),
                "{name}"
            );
            let body_file = exchange["response"]["bodyFile"].as_str().unwrap();
            assert_eq!(
                response.body,
                std::fs::read(dir.join(body_file)).unwrap(),
                "{name}: the replayed body differs from {body_file}"
            );
        }
        replay.finish().unwrap_or_else(|e| panic!("{name}: {e}"));
        compared += 1;
    }
    assert_floor("recorded", compared, RECORDED_FLOOR);
}

/// The count of layout files under `tests/fixtures/layouts` this file checks.
const LAYOUT_FLOOR: usize = 1;

fn layout_entries<'a>(layout: &'a Value, key: &str, file: &str) -> &'a Vec<Value> {
    layout[key]
        .as_array()
        .unwrap_or_else(|| panic!("{file}: `{key}` is not a list"))
}

#[test]
fn every_layout_parses_has_relative_paths_and_leaves_nothing_of_the_title() {
    let root = fixtures_root().join("layouts");
    let title: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures_root().join("transcripts/CAPTURE_TITLE.json")).unwrap(),
    )
    .unwrap();
    let app = title["appName"].as_str().expect("CAPTURE_TITLE appName");

    let mut files: Vec<_> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", root.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();

    let mut compared = 0;
    for path in &files {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let layout: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap())
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(
            layout["gogdlVersion"]
                .as_str()
                .is_some_and(|v| !v.is_empty()),
            "{file}: no gogdlVersion"
        );
        assert!(layout["source"].is_string(), "{file}: no source");
        assert!(
            layout["uninstallerPresent"].is_boolean(),
            "{file}: no uninstallerPresent"
        );
        for key in ["before", "after"] {
            for entry in layout_entries(&layout, key, &file) {
                let rel = entry["path"].as_str().expect("an entry path");
                assert!(
                    ["install", "support", "gogdlConfig"]
                        .contains(&entry["root"].as_str().unwrap_or_default()),
                    "{file}: an unknown root"
                );
                assert!(entry["bytes"].is_u64(), "{file}: an entry without bytes");
                assert!(
                    !rel.is_empty()
                        && !rel.starts_with('/')
                        && !rel.contains(':')
                        && !rel.split('/').any(|part| part == ".."),
                    "{file}: a path is not relative"
                );
            }
        }
        assert!(
            !layout_entries(&layout, "before", &file).is_empty(),
            "{file}: nothing was there before"
        );
        for entry in layout_entries(&layout, "after", &file) {
            let root = entry["root"].as_str().unwrap_or_default();
            let rel = entry["path"].as_str().unwrap_or_default();
            assert!(
                root != "install" && root != "support",
                "{file}: `after` still has an {root} entry"
            );
            assert!(
                !rel.split('/').any(|part| part == app),
                "{file}: `after` still has the title's manifest"
            );
        }
        compared += 1;
    }
    assert_floor("layouts", compared, LAYOUT_FLOOR);
}
