//! The Rust replay of `golden/library` (92.2-04 recorded it from the real `NileLibraryManager`, D-13, D-18), through
//! `gamelib_nile::library`: loading nile's files into library entries, the refresh, install info and state, the install path,
//! the `fuel.json` reader and the update list, on three platforms, in one family count at the MANIFEST floor.
//!
//! **What a case compares.** Per case, against the recording: the answer (`result`), the runner calls (argv, runner, env, abort
//! id, log message prefix, observe, skip-error-handler and spawn class), the log lines in order (level, prefix, text), the
//! `nileSignInChanged` verdict frames against the TS notes (`probePublished`), the sign-in epoch's effect (a stale verdict), the
//! stored library list, the install-info entries and the expiry latch (`state.stored`), the writes the nile stores took, in
//! order (`state.writes`), and the files the entry wrote or removed in nile's config folder. The log targets are the shell's to
//! hand, so they are not compared.
//!
//! **Deltas.** Rust differs from the TS in a few named places (`golden/library/deltas.json`, each with its reason). A recorded
//! case a delta changes is compared against what Rust does instead, spelled out in [`rust_expects`]; the DELTAS list holds
//! exactly the keys of the file. Where a comparison is looser than the recording says, it says so at the comparison:
//!
//! - a recorded `writes` list is compared with consecutive identical writes collapsed, on both sides: the recording is the
//!   TS stores' `set` and `delete` *calls*, and a Rust `set` of a value the store already holds changes nothing and so is no
//!   event (`install-state-unchanged` records the same list twice);
//! - a recorded file is compared as parsed JSON: the Rust seed writer cannot keep key order (serde_json's objects are sorted
//!   in this workspace), while the crate's own `installed.json` bytes keep nile's order (pinned by a test of its own);
//! - `state.stored.userData` is not compared: the sign-in state is `current_user.json` (92.2-16), the TS `userData` copy is
//!   not Rust's to keep.
//!
//! A comparison is proved able to fail: a case with one field edited fails naming the case and the field.

use std::cmp::Reverse;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::sinks::EngineUi;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::{Http, HttpError, HttpFuture, Request};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_log::format::is_js_space;
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};
use gamelib_nile::library::stores::{self, NileCache};
use gamelib_nile::library::{self, fuel, install_info, load, refresh};
use gamelib_nile::runner::{NileRunner, SeamFuture};
use gamelib_nile::testing::{
    assert_floor, expected_abort_id, golden_cases, golden_dir, host_form_value,
    load_transcript_named, manifest_of, HOST_WINDOWS,
};
use gamelib_store::host::{OpSummary, StoreChange, StoreHost};
use gamelib_store::json::Json;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

/// An `Http` that fails every request: nothing a test does may leave the process.
struct NoHttp;

impl Http for NoHttp {
    fn send(&self, _request: Request) -> HttpFuture<'_> {
        Box::pin(async { Err(HttpError::Network("no network in a test".to_string())) })
    }
}

/// The cases of `golden/library`; the committed `MANIFEST.json` must equal it.
const LIBRARY_REPLAY_FLOOR: usize = 168;

/// The names `golden/library/deltas.json` holds: each is where Rust differs from the TypeScript, with its reason.
const DELTAS: &[&str] = &[
    "nile-change-install-path-never-rewrites-an-unread-installed-json",
    "nile-corrupt-installed-json-log-has-no-parser-text",
    "nile-corrupt-library-json-is-logged-not-thrown",
    "nile-fuel-json-read-error-has-no-parser-text",
    "nile-get-game-has-no-instance-cache",
    "nile-init-does-not-migrate-a-global-nile-config",
    "nile-install-info-errors-are-fixed-words",
    "nile-install-info-has-its-own-abort-id",
    "nile-latch-clear-is-the-shell-owners",
    "nile-list-updates-errors-are-fixed-words",
    "nile-refresh-is-single-flight",
    "nile-sync-error-line-is-not-a-proven-session",
    "nile-sync-missing-token-is-expired",
    "nile-sync-undecryptable-token-is-expired",
    "nile-unresolvable-nile-makes-no-recorded-call",
    "nile-verdict-log-line-is-the-ts-owners",
];

/// The path tokens the goldens write where a real root stood in the recording.
const PATH_PLACEHOLDERS: &[&str] = &["<HOME>", "<CONFIG>", "<BIN>", "<ARCH>"];

/// What the user's synthetic account is (the oracle's `ORACLE_USER`).
const STANDARD_USER: &str = r#"{"user_id":"synthetic-user","name":"Synthetic User"}"#;

/// The oracle's four synthetic app ids: `state.stored.nile_install_info` has one slot for each.
const APPS: [&str; 4] = [
    "oracle-app-0001",
    "oracle-app-0002",
    "oracle-app-0003",
    "oracle-app-0004",
];

// ---------------------------------------------------------------------------------------------------------
// The recording seams
// ---------------------------------------------------------------------------------------------------------

/// Every line the crate logs, as the goldens spell one: `LEVEL Prefix: text`.
#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<String>>,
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
            .push(format!("{} {}: {msg}", level.as_str(), prefix.as_str()));
    }
}

/// The frames the crate sends the sidecar: `[channel, payload]`.
#[derive(Default)]
struct Frames {
    sent: Mutex<Vec<Value>>,
}

impl Frames {
    /// The frames of one channel, payloads only.
    fn on(&self, channel: &str) -> Vec<Value> {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|frame| frame[0] == channel)
            .map(|frame| frame[1].clone())
            .collect()
    }
}

impl EngineUi for Frames {
    fn notify(&self, _title: &str, _body: &str) {}

    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        false
    }

    fn raise_main_window(&self) {}

    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        self.sent.lock().unwrap().push(json!([
            channel,
            args.first().cloned().unwrap_or(Value::Null)
        ]));
    }
}

/// One scripted reply: what the child prints and how the run ends.
enum Reply {
    /// The `ExecResult` the recording holds, handed back as it is. The run prints nothing.
    Result(ExecResult),
    /// A run that prints `chunks` (to an observer), writes `writes` into nile's config folder first, and exits with `code`.
    Transcript {
        chunks: Vec<(Pipe, String)>,
        code: Option<i64>,
        writes: Vec<(String, String)>,
        /// A sign-in lands while the run is in flight.
        sign_in: bool,
    },
}

/// A [`NileRunner`] that records every call it is handed and answers the scripted reply for that call, the way `callRunner`
/// builds a result.
struct ReplayRunner {
    replies: Mutex<VecDeque<Reply>>,
    calls: Mutex<Vec<RunnerCallArgs>>,
    /// Filled once the context exists: a reply that writes files or moves the sign-in epoch needs it.
    ctx: Mutex<Option<NileCtx>>,
}

impl ReplayRunner {
    fn new(replies: Vec<Reply>) -> Arc<ReplayRunner> {
        Arc::new(ReplayRunner {
            replies: Mutex::new(replies.into()),
            calls: Mutex::new(Vec::new()),
            ctx: Mutex::new(None),
        })
    }

    fn calls(&self) -> Vec<RunnerCallArgs> {
        self.calls.lock().unwrap().clone()
    }
}

fn trimmed(text: &str) -> String {
    text.trim_matches(is_js_space).to_string()
}

impl NileRunner for ReplayRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            // A real run takes time: a second caller that starts meanwhile finds it in flight.
            tokio::task::yield_now().await;
            let observe = args.observe;
            self.calls.lock().unwrap().push(args);
            let reply = self.replies.lock().unwrap().pop_front();
            let Some(reply) = reply else {
                return ExecResult {
                    stdout: String::new(),
                    stderr: "no scripted reply".to_string(),
                    full_command: String::new(),
                    error: Some("no scripted reply".to_string()),
                    abort: None,
                };
            };
            let (chunks, code, writes, sign_in) = match reply {
                Reply::Result(result) => return result,
                Reply::Transcript {
                    chunks,
                    code,
                    writes,
                    sign_in,
                } => (chunks, code, writes, sign_in),
            };
            let ctx = self.ctx.lock().unwrap().clone();
            if let Some(ctx) = &ctx {
                for (rel, text) in &writes {
                    let target = ctx.paths.nile_config.join(rel);
                    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                    std::fs::write(target, text).unwrap();
                }
                if sign_in {
                    gamelib_nile::auth::bump_epoch_for_test(ctx);
                }
            }
            let (mut stdout, mut stderr) = (String::new(), String::new());
            for (pipe, text) in &chunks {
                if observe {
                    sink.chunk(*pipe, text);
                }
                match pipe {
                    Pipe::Stdout => stdout.push_str(text),
                    Pipe::Stderr => stderr.push_str(text),
                }
            }
            match code {
                Some(code) if code != 0 => {
                    let message = format!("Process exited with code {code}");
                    ExecResult {
                        stdout: String::new(),
                        stderr: message.clone(),
                        full_command: String::new(),
                        error: Some(message),
                        abort: None,
                    }
                }
                _ => ExecResult {
                    stdout: trimmed(&stdout),
                    stderr: trimmed(&stderr),
                    full_command: String::new(),
                    error: None,
                    abort: None,
                },
            }
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// Roots, platforms and the context
// ---------------------------------------------------------------------------------------------------------

/// `process.arch` of this build, the segment under `bin/`.
fn node_arch() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86") {
        "ia32"
    } else {
        "other"
    }
}

/// The real roots of one replayed case and the swap back to the recording's placeholders.
struct Roots {
    home: PathBuf,
    config: PathBuf,
    bin: PathBuf,
}

impl Roots {
    fn normalise(&self, text: &str) -> String {
        let mut pairs = [
            (self.config.to_string_lossy().into_owned(), "<CONFIG>"),
            (self.bin.to_string_lossy().into_owned(), "<BIN>"),
            (self.home.to_string_lossy().into_owned(), "<HOME>"),
        ];
        pairs.sort_by_key(|(real, _)| Reverse(real.len()));
        let mut out = text.to_string();
        for (real, placeholder) in &pairs {
            out = out.replace(real.as_str(), placeholder);
        }
        let out = host_form_value(
            &Value::String(out),
            &["<CONFIG>", "<BIN>", "<HOME>"],
            HOST_WINDOWS,
        );
        out.as_str()
            .unwrap_or_default()
            .replace(&format!("<BIN>/{}", node_arch()), "<BIN>/<ARCH>")
    }

    /// [`Roots::normalise`] over every string of a value.
    fn normalise_value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.normalise(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.normalise_value(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.normalise_value(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// `<HOME>` in a seed is the case's real home.
    fn expand_home(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => {
                Value::String(text.replace("<HOME>", &self.home.to_string_lossy()))
            }
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.expand_home(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.expand_home(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

fn platform_of(name: &str, case: &Value) -> Result<Platform, String> {
    match case["platform"].as_str() {
        Some("darwin") => Ok(Platform::Mac),
        Some("linux") => Ok(Platform::Linux),
        Some("win32") => Ok(Platform::Windows),
        other => Err(format!("{name}: a platform of {other:?}")),
    }
}

fn engine_platform(platform: Platform) -> EnginePlatform {
    match platform {
        Platform::Mac => EnginePlatform::Mac,
        Platform::Windows => EnginePlatform::Windows,
        Platform::Linux => EnginePlatform::Linux,
    }
}

fn info_platform(platform: Platform) -> InfoPlatform {
    match platform {
        Platform::Mac => InfoPlatform::Mac,
        Platform::Windows => InfoPlatform::Windows,
        Platform::Linux => InfoPlatform::Linux,
    }
}

/// Writes the bundled nile the resolver looks for, for `platform` under `public/bin/<arch>`.
fn write_bundled_nile(public: &Path, platform: Platform) {
    let mut dir = public.join("bin").join(node_arch());
    let file = match platform {
        Platform::Mac => {
            dir = dir.join("darwin").join("nile");
            "nile"
        }
        Platform::Linux => {
            dir = dir.join("linux");
            "nile"
        }
        Platform::Windows => {
            dir = dir.join("win32");
            "nile.exe"
        }
    };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), b"").unwrap();
}

/// The launch context over a case's roots: its log recorder and the UI the frames go to.
fn launch_ctx(
    app: &Path,
    user_data: &Path,
    platform: Platform,
    public: PathBuf,
    recorder: Arc<Recorder>,
    ui: Arc<Frames>,
) -> Arc<LaunchCtx> {
    let shutdown = Shutdown::new();
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            engine_platform(platform),
            EnginePaths {
                app_folder: app.to_path_buf(),
                user_data: user_data.to_path_buf(),
                tools_path: app.join("tools"),
                user_home: app.join("home"),
                temp: app.join("temp"),
            },
            shutdown.clone(),
        )
        .with_online(true)
        .with_ui(ui),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), app.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform(platform),
        InfoPaths {
            app_folder: app.to_path_buf(),
            user_data: user_data.to_path_buf(),
            temp: app.join("temp"),
            public_dir: Some(public),
        },
        "0.0.0-test".to_string(),
        shutdown,
        Arc::new(NoHttp),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder))
}

// ---------------------------------------------------------------------------------------------------------
// The replies a case scripts
// ---------------------------------------------------------------------------------------------------------

fn exec_of(result: &Value) -> ExecResult {
    ExecResult {
        stdout: result["stdout"].as_str().unwrap_or("").to_string(),
        stderr: result["stderr"].as_str().unwrap_or("").to_string(),
        full_command: String::new(),
        error: result["error"].as_str().map(str::to_string),
        abort: result["abort"].as_bool(),
    }
}

/// The chunks the `at`-th run printed, from the recording's `delivered`.
fn delivered_chunks(case: &Value, at: usize) -> Vec<(Pipe, String)> {
    case["delivered"][at]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|chunk| {
            let pipe = if chunk["pipe"] == "stdout" {
                Pipe::Stdout
            } else {
                Pipe::Stderr
            };
            (pipe, chunk["text"].as_str().unwrap_or("").to_string())
        })
        .collect()
}

/// The exit code a transcript reply ends with: the named transcript's, or the one an inline reply carries.
fn exit_code(reply: &Value) -> Option<i64> {
    let transcript = &reply["transcript"];
    match transcript {
        Value::String(name) => load_transcript_named(name).meta["exit"]["code"].as_i64(),
        other => other["meta"]["exit"]["code"].as_i64(),
    }
}

fn replies_of(name: &str, case: &Value) -> Result<Vec<Reply>, String> {
    let input = &case["input"];
    case["reply"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(at, reply)| {
            if reply["result"].is_object() {
                return Ok(Reply::Result(exec_of(&reply["result"])));
            }
            if reply["transcript"].is_null() {
                return Err(format!(
                    "{name}: reply {at} holds no result and no transcript"
                ));
            }
            let writes = input["syncWrites"]
                .as_object()
                .map(|files| {
                    files
                        .iter()
                        .map(|(rel, value)| (rel.clone(), value.clone()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(Reply::Transcript {
                chunks: delivered_chunks(case, at),
                code: exit_code(reply),
                writes: writes
                    .into_iter()
                    .map(|(rel, value)| (rel, value.to_string()))
                    .collect(),
                sign_in: input["signInLandsDuringSync"] == true,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// One replay context
// ---------------------------------------------------------------------------------------------------------

/// What the nile stores took, in order (`state.writes`), as the host reports it.
#[derive(Default)]
struct Writes {
    seen: Mutex<Vec<Value>>,
}

struct Replay {
    _root: tempfile::TempDir,
    roots: Roots,
    runner: Arc<ReplayRunner>,
    recorder: Arc<Recorder>,
    frames: Arc<Frames>,
    writes: Arc<Writes>,
    ctx: NileCtx,
}

fn write_seed_file(root: &Path, rel: &str, value: &Value, roots: &Roots) {
    let target = root.join(rel);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    let text = match value {
        Value::String(text) => text.clone(),
        other => serde_json::to_string(&roots.expand_home(other)).unwrap(),
    };
    std::fs::write(target, text).unwrap();
}

fn json_of(value: &Value) -> Json {
    Json::from(value.clone())
}

/// The store a change belongs to, as the recording names it.
fn store_name(key: &str) -> Option<&'static str> {
    if key.ends_with("nile_library") {
        Some("nile_library")
    } else if key.ends_with("nile_install_info") {
        Some("nile_install_info")
    } else if key.ends_with("nile_store/config") {
        Some("nileConfigStore")
    } else {
        None
    }
}

fn record_change(writes: &Writes, change: &StoreChange) {
    let Some(store) = store_name(&change.store) else {
        return;
    };
    let entry = match &change.op {
        OpSummary::Set { key } if !key.starts_with("__timestamp") => json!({
            "store": store, "op": "set", "key": key,
            "value": change.value.as_ref().map(|v| v.to_value()).unwrap_or(Value::Null),
        }),
        OpSummary::Delete { key } if !key.starts_with("__timestamp") => {
            json!({ "store": store, "op": "delete", "key": key })
        }
        _ => return,
    };
    writes.seen.lock().unwrap().push(entry);
}

/// Whether the case wants a nile that cannot be started (the recording's runner rejected).
fn runner_cannot_start(case: &Value) -> bool {
    case["case"]
        .as_str()
        .is_some_and(|name| name.starts_with("refresh-runner-rejects"))
}

fn replay_ctx(name: &str, case: &Value) -> Result<Replay, String> {
    let platform = platform_of(name, case)?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let home = root.path().join("home");
    let app = root.path().join("app");
    let public = root.path().join("public");
    for dir in [&home, &app, &public] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if !runner_cannot_start(case) {
        write_bundled_nile(&public, platform);
    }
    let paths = NilePaths::derive(&app, &home, &root.path().join("tools"));
    let roots = Roots {
        home: home.clone(),
        config: paths.config_dir.clone(),
        bin: public.join("bin"),
    };

    let recorder = Arc::new(Recorder::default());
    let frames = Arc::new(Frames::default());
    let runner = ReplayRunner::new(replies_of(name, case)?);
    let launch = launch_ctx(
        &app,
        &home,
        platform,
        public,
        recorder.clone(),
        frames.clone(),
    );
    let ctx = NileCtx::new(launch, paths, platform).with_runner(runner.clone());
    *runner.ctx.lock().unwrap() = Some(ctx.clone());
    let writes = Arc::new(Writes::default());

    // The seed, applied in the oracle's order, before any store write is recorded.
    let seed = &case["input"]["seed"];
    let config_root = &ctx.paths.nile_config;
    if seed["removeConfigDir"] == true {
        let _ = std::fs::remove_dir_all(&ctx.paths.config_dir);
    }
    if let Some(files) = seed["warm"]["config"].as_object() {
        for (rel, value) in files {
            write_seed_file(config_root, rel, value, &roots);
        }
        library::reload(&ctx);
        stores::write_library(&ctx, library::entries(&ctx))
            .map_err(|_| format!("{name}: the warm library could not be stored"))?;
    }
    for (rel, value) in seed["config"].as_object().into_iter().flatten() {
        write_seed_file(config_root, rel, value, &roots);
    }
    for (rel, value) in seed["home"].as_object().into_iter().flatten() {
        write_seed_file(&home, rel, value, &roots);
    }
    if seed["signedIn"] == true {
        write_seed_file(
            config_root,
            "current_user.json",
            &Value::String(STANDARD_USER.to_string()),
            &roots,
        );
        // Signed in with a token: `<md5(user_id)>.enc` beside the account file.
        write_seed_file(
            config_root,
            "5a2d80ca57ea2ebdfb8b521cbba19dd5.enc",
            &Value::String("never read".to_string()),
            &roots,
        );
    }
    if seed["expired"] == true {
        stores::config_store(&ctx)
            .and_then(|store| {
                store
                    .set(stores::EXPIRED_KEY, Json::Bool(true))
                    .map_err(|_| stores::StoreUnavailable)
            })
            .map_err(|_| format!("{name}: the expiry latch could not be seeded"))?;
    }
    if let Some(list) = seed["libraryStore"].as_array() {
        let entries = list
            .iter()
            .map(|entry| json_of(&roots.expand_home(entry)))
            .collect();
        stores::write_library(&ctx, entries)
            .map_err(|_| format!("{name}: the library store could not be seeded"))?;
    }
    for (app, value) in seed["installStore"].as_object().into_iter().flatten() {
        stores::cache(&ctx, NileCache::InstallInfo)
            .and_then(|view| {
                view.set(app, json_of(&roots.expand_home(value)))
                    .map_err(|_| stores::StoreUnavailable)
            })
            .map_err(|_| format!("{name}: the install store could not be seeded"))?;
    }
    // Everything seeded has reached the host's dispatcher before the recording starts.
    settle(&ctx);
    let sink = writes.clone();
    ctx.launch
        .engine
        .host
        .on_any_change(Box::new(move |change| record_change(&sink, change)));

    Ok(Replay {
        _root: root,
        roots,
        runner,
        recorder,
        frames,
        writes,
        ctx,
    })
}

/// Waits until every store change already queued has been delivered to the listeners.
fn settle(ctx: &NileCtx) {
    let (tx, rx) = std::sync::mpsc::channel();
    ctx.launch.engine.host.post(Box::new(move || {
        let _ = tx.send(());
    }));
    rx.recv_timeout(std::time::Duration::from_secs(10))
        .expect("the store host's dispatcher answers");
}

// ---------------------------------------------------------------------------------------------------------
// Comparison
// ---------------------------------------------------------------------------------------------------------

/// Both sides go through `host_form_value` first (D-13): the recordings are darwin and linux runs, replayed on every host, and
/// on a Windows host the crate joins with `\` where the recording has `/`.
fn same(name: &str, at: usize, field: &str, got: Value, recorded: Value) -> Result<(), String> {
    let got = host_form_value(&got, PATH_PLACEHOLDERS, HOST_WINDOWS);
    let recorded = host_form_value(&recorded, PATH_PLACEHOLDERS, HOST_WINDOWS);
    if got == recorded {
        Ok(())
    } else {
        Err(format!(
            "{name}: call {at}: {field}: the crate has {got}, the recording has {recorded}"
        ))
    }
}

fn same_case(name: &str, field: &str, got: Value, recorded: Value) -> Result<(), String> {
    let got = host_form_value(&got, PATH_PLACEHOLDERS, HOST_WINDOWS);
    let recorded = host_form_value(&recorded, PATH_PLACEHOLDERS, HOST_WINDOWS);
    if got == recorded {
        Ok(())
    } else {
        Err(format!(
            "{name}: {field}: the crate has {got}, the recording has {recorded}"
        ))
    }
}

/// What the crate was handed for one call, against what the recording has (no log targets: they are the shell's).
fn check_call(
    name: &str,
    at: usize,
    args: &RunnerCallArgs,
    recorded: &Value,
    roots: &Roots,
) -> Result<(), String> {
    let words: Vec<String> = args
        .command_parts
        .iter()
        .map(|w| roots.normalise(w))
        .collect();
    same(
        name,
        at,
        "commandParts",
        json!(words),
        recorded["commandParts"].clone(),
    )?;
    let runner = &args.runner;
    same(
        name,
        at,
        "runner",
        json!({
            "name": runner.name.as_str(),
            "bin": runner.bin,
            "dir": runner.dir.as_deref().map(|d| roots.normalise(d)),
            "logPrefix": runner.log_prefix,
        }),
        recorded["runner"].clone(),
    )?;
    let env: Vec<Value> = args
        .env
        .0
        .iter()
        .map(|(k, v)| json!([k, roots.normalise(v)]))
        .collect();
    same(name, at, "env", Value::Array(env), recorded["env"].clone())?;
    same(
        name,
        at,
        "abortId",
        json!(args.abort_id),
        expected_abort_id(recorded),
    )?;
    same(
        name,
        at,
        "logMessagePrefix",
        json!(args.log_message_prefix),
        recorded
            .get("logMessagePrefix")
            .cloned()
            .unwrap_or(Value::Null),
    )?;
    same(
        name,
        at,
        "observe",
        json!(args.observe),
        json!(recorded["observe"].as_bool().unwrap_or(false)),
    )?;
    same(
        name,
        at,
        "skipErrorHandler",
        json!(args.skip_error_handler),
        json!(recorded["skipErrorHandler"].as_bool().unwrap_or(false)),
    )?;
    if args.spawn_class != SpawnClassArg::Helper {
        return Err(format!("{name}: call {at}: spawnClass: not a helper"));
    }
    Ok(())
}

/// A thrown answer is compared by the fact that it threw: the TS message is a V8 text, Rust's a fixed word.
fn norm_threw(value: &Value) -> Value {
    match value {
        Value::Object(map) if map.contains_key("threw") && map.len() == 1 => {
            json!({ "threw": true })
        }
        other => other.clone(),
    }
}

fn base_name(name: &str) -> &str {
    name.split("--").next().unwrap_or(name)
}

/// The case's own name (its `case` field): a test that edits a copy runs it under another name for its messages.
fn own_name<'a>(name: &'a str, case: &'a Value) -> &'a str {
    case["case"].as_str().unwrap_or(name)
}

/// What a case expects of the crate: the TS's recording, except where a delta says Rust does something else.
struct Expect {
    /// The answer, in the shape [`run_entry`] builds (`{returned}` or `{threw}`).
    result: Value,
    log: Vec<String>,
    /// The runner calls the crate makes (the recording's first `n`).
    runner_calls: usize,
    /// The `nileSignInChanged` payloads.
    verdict_frames: Vec<Value>,
    /// The nile store writes.
    writes: Vec<Value>,
    /// What `state.stored.expired` holds after the entry (the recording's, unless a delta says otherwise).
    expired: Value,
}

/// The verdict frame a TS `probePublished` map stands for.
fn verdict_frame(outcome: &str) -> Value {
    json!({ "kind": "verdict", "outcome": outcome })
}

/// The expectation of a recorded TS case, with the deltas applied (each named in `deltas.json`).
fn rust_expects(name: &str, case: &Value) -> Result<Expect, String> {
    let base = base_name(own_name(name, case));
    let result = norm_threw(&case["result"]);
    let mut log: Vec<String> = case["log"]
        .as_array()
        .ok_or_else(|| format!("{name}: no log"))?
        .iter()
        .map(|l| l.as_str().unwrap_or_default().to_string())
        .collect();
    let mut runner_calls = case["runnerCalls"].as_array().map_or(0, Vec::len);
    let mut verdict_frames: Vec<Value> = case["state"]["probePublished"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|published| published["nile"].as_str().map(verdict_frame))
        .collect();
    let mut writes: Vec<Value> = case["state"]["writes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    // The recording is the stores' `set` and `delete` calls: consecutive identical ones are one change.
    writes.dedup();
    let mut expired = case["state"]["stored"]["expired"].clone();

    // delta nile-latch-clear-is-the-shell-owners: the crate never writes `expired` (92.3 CR-01). The TS refresh deleted a
    // latched key on a healthy sync; in Rust the shell's sign-in owner does, from the verdict frame, so the crate's stores
    // keep the seeded latch and take no such write.
    let clears_latch =
        |w: &Value| w["store"] == "nileConfigStore" && w["op"] == "delete" && w["key"] == "expired";
    if writes.iter().any(clears_latch) {
        writes.retain(|w| !clears_latch(w));
        writes.dedup();
        expired = if case["input"]["seed"]["expired"] == true {
            json!(true)
        } else {
            Value::Null
        };
    }

    // delta nile-verdict-log-line-is-the-ts-owners
    log.retain(|line| !line.starts_with("INFO Backend: [signInProbe] nile verdict="));
    // delta nile-corrupt-installed-json-log-has-no-parser-text
    for line in &mut log {
        if line
            .starts_with("ERROR Nile: Corrupted installed.json file, cannot load installed games ")
        {
            *line = "ERROR Nile: Corrupted installed.json file, cannot load installed games"
                .to_string();
        }
    }
    // delta nile-fuel-json-read-error-has-no-parser-text
    for line in &mut log {
        if let Some(at) = line.find(": SyntaxError: JSON5") {
            if line.starts_with("ERROR Nile: Could not read ") {
                line.truncate(at);
                line.push_str(": invalid JSON5");
            }
        }
    }

    match base {
        // delta nile-refresh-is-single-flight: two callers, one `library sync`, one load, one write, one verdict.
        "refresh-concurrent" => {
            runner_calls = 1;
            let mut seen = std::collections::HashSet::new();
            log.retain(|line| seen.insert(line.clone()));
            verdict_frames.truncate(1);
            writes.truncate(1);
        }
        // delta nile-init-does-not-migrate-a-global-nile-config: there is no global config to copy, no account is signed in,
        // so the refresh answers its default and does nothing else.
        "init-migrates-global-config" => {
            log = Vec::new();
            runner_calls = 0;
            verdict_frames = Vec::new();
            writes = Vec::new();
        }
        // delta nile-unresolvable-nile-makes-no-recorded-call: Rust resolves the binary first and runs nothing.
        "refresh-runner-rejects" => runner_calls = 0,
        // delta nile-change-install-path-never-rewrites-an-unread-installed-json: an app with no installed record writes
        // nothing, so the write's INFO line is not logged.
        "change-install-path-unknown-game" => {
            log.retain(|line| !line.starts_with("INFO Nile: Updated install path for "));
        }
        _ => {}
    }
    Ok(Expect {
        result,
        log,
        runner_calls,
        verdict_frames,
        writes,
        expired,
    })
}

/// The `{ library, installed }` dump of the two in-memory maps (the oracle's `memory`).
fn memory(ctx: &NileCtx) -> Value {
    json!({
        "library": library::entries(ctx).iter().map(Json::to_value).collect::<Vec<_>>(),
        "installed": library::installed_records(ctx).iter().map(Json::to_value).collect::<Vec<_>>(),
    })
}

/// The answer of a call that may be absent: `{returned: v}`, `null` for none.
fn returned(value: Option<Json>) -> Value {
    json!({ "returned": value.map_or(Value::Null, |v| v.to_value()) })
}

/// How an entry's answer is spelled: a single call's `{returned: v}` or `{threw}`, a pair's plain array.
async fn run_entry(name: &str, case: &Value, replay: &Replay) -> Result<Value, String> {
    let ctx = &replay.ctx;
    let input = &case["input"];
    let host = RunnerHost::default();
    let app = input["appName"].as_str().unwrap_or_default();
    if input["libraryLoaded"] == true {
        library::reload(ctx);
    }
    let answer = match case["entry"].as_str().unwrap_or("") {
        "NileLibraryManager.loadGamesInAccount" => {
            // The oracle loads over an installed map the manager already holds: `refreshInstalled` ran at boot.
            load::refresh_installed(ctx);
            load::load_games_in_account(ctx);
            json!({ "returned": memory(ctx) })
        }
        "NileLibraryManager.refreshInstalled" => {
            load::refresh_installed(ctx);
            json!({ "returned": memory(ctx) })
        }
        "NileLibraryManager.getInstallMetadata" => returned(load::get_install_metadata(ctx, app)),
        "NileLibraryManager.removeFromInstalledConfig" => {
            load::remove_from_installed_config(ctx, app);
            json!({ "returned": memory(ctx) })
        }
        "NileLibraryManager.getGameInfo" => {
            let first = load::get_game_info(ctx, app, false);
            match input["then"].as_object() {
                None => returned(first),
                Some(then) => {
                    let again = load::get_game_info(
                        ctx,
                        then["appName"].as_str().unwrap_or_default(),
                        then["forceReload"] == true,
                    );
                    json!({ "returned": {
                        "reloaded": first.map_or(Value::Null, |v| v.to_value()),
                        "forced": again.map_or(Value::Null, |v| v.to_value()),
                    } })
                }
            }
        }
        // delta nile-get-game-has-no-instance-cache: Rust has no `NileGame` objects to cache, so what is compared is what the
        // cache promised: the same game twice is the same answer, and another game is not.
        "NileLibraryManager.getGame" => {
            let find = |wanted: &str| {
                library::entries(ctx)
                    .into_iter()
                    .find(|entry| entry.get("app_name").and_then(Json::as_str) == Some(wanted))
            };
            let (first, second, other) = (find(app), find(app), find("oracle-app-0002"));
            // A game that is not in the library has no entry to be the same as.
            let known = first.is_some();
            json!({ "returned": { "same": first == second, "other": known && first == other } })
        }
        "NileLibraryManager.getListOfGames" => json!({ "returned": Value::Array(
            stores::stored_library(ctx).iter().map(Json::to_value).collect()) }),
        "NileLibraryManager.getInstallInfo" => {
            match install_info::install_info(ctx, &host, app).await {
                Ok(info) => json!({ "returned": info.to_value() }),
                Err(_) => json!({ "threw": true }),
            }
        }
        "NileLibraryManager.installState" => {
            install_info::install_state(ctx, app, input["state"] == true);
            json!({ "returned": memory(ctx) })
        }
        "NileLibraryManager.installState x2" => {
            for _ in 0..input["calls"].as_u64().unwrap_or(1) {
                install_info::install_state(ctx, app, input["state"] == true);
            }
            json!({ "returned": memory(ctx) })
        }
        "NileLibraryManager.syncEntryInstallFields" => {
            // The oracle fills the installed map from the file first (`installState` is its public caller).
            load::refresh_installed(ctx);
            install_info::sync_entry_install_fields(ctx, app);
            json!({ "returned": memory(ctx) })
        }
        "NileLibraryManager.changeGameInstallPath" => {
            let new_path = roots_expand(&replay.roots, &input["newAppPath"]);
            install_info::change_install_path(ctx, app, &new_path);
            json!({ "returned": memory(ctx) })
        }
        "NileLibraryManager.changeVersionPinnedStatus" => {
            install_info::change_version_pinned_status(ctx, app, input["status"] == true);
            json!({ "returned": Value::Null })
        }
        "NileLibraryManager.fetchFuelJSON" => {
            let explicit = input["installedPath"]
                .as_str()
                .map(|p| roots_expand(&replay.roots, &json!(p)));
            let fuel = fuel::fetch_fuel_json(ctx, app, explicit.as_deref());
            json!({ "returned": fuel.unwrap_or(Value::Null) })
        }
        "NileLibraryManager.listUpdateableGames" => {
            match refresh::list_updateable_games(ctx, &host).await {
                Ok(names) => json!({ "returned": names }),
                Err(_) => json!({ "threw": true }),
            }
        }
        "NileLibraryManager.refresh" => {
            json!({ "returned": refresh::refresh(ctx, &host).await })
        }
        "NileLibraryManager.refresh x2" => {
            let (a, b) = tokio::join!(refresh::refresh(ctx, &host), refresh::refresh(ctx, &host));
            json!({ "returned": [a, b] })
        }
        // delta nile-init-does-not-migrate-a-global-nile-config: Rust has no init; the boot's refresh is the shell's.
        "NileLibraryManager.init" => {
            json!({ "returned": { "refreshed": refresh::refresh(ctx, &host).await } })
        }
        other => return Err(format!("{name}: no entry for `{other}`")),
    };
    Ok(answer)
}

/// A seeded path with `<HOME>` as the case's real home.
fn roots_expand(roots: &Roots, value: &Value) -> String {
    roots
        .expand_home(value)
        .as_str()
        .unwrap_or_default()
        .to_string()
}

// ---------------------------------------------------------------------------------------------------------
// The files
// ---------------------------------------------------------------------------------------------------------

/// Every regular file under nile's config folder, `{ "<relative path>": "<text>" }`.
fn snapshot_files(root: &Path) -> BTreeMap<String, String> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<String, String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, out);
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, text);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// A file's text as the comparison reads it: parsed JSON where it is JSON (key order is not compared), else the text.
fn file_value(roots: &Roots, text: &str) -> Value {
    match serde_json::from_str::<Value>(text) {
        Ok(value) => roots.normalise_value(&value),
        Err(_) => Value::String(roots.normalise(text)),
    }
}

// ---------------------------------------------------------------------------------------------------------
// One case
// ---------------------------------------------------------------------------------------------------------

/// What the crate holds in the stores after a case, in the recording's `state.stored` shape (without `userData`).
fn stored_state(replay: &Replay) -> Value {
    let ctx = &replay.ctx;
    let library = match stores::cache(ctx, NileCache::Library)
        .ok()
        .and_then(|view| view.get_opt(stores::LIBRARY_KEY))
    {
        Some(list) => replay.roots.normalise_value(&list.to_value()),
        None => Value::Null,
    };
    let installs: serde_json::Map<String, Value> = APPS
        .iter()
        .map(|app| {
            let value = stores::cache(ctx, NileCache::InstallInfo)
                .ok()
                .and_then(|view| view.get_opt(app))
                .map(|v| replay.roots.normalise_value(&v.to_value()))
                .unwrap_or(Value::Null);
            ((*app).to_string(), value)
        })
        .collect();
    json!({
        "nile_library": library,
        "nile_install_info": installs,
        "expired": if stores::expired(ctx) { json!(true) } else { Value::Null },
    })
}

/// Replays one case. `Ok` is a compared case.
async fn replay_case(name: &str, case: &Value) -> Result<(), String> {
    let replay = replay_ctx(name, case)?;
    let expect = rust_expects(name, case)?;
    let before = snapshot_files(&replay.ctx.paths.nile_config);
    let answer = run_entry(name, case, &replay).await?;
    settle(&replay.ctx);

    same_case(
        name,
        "result",
        replay.roots.normalise_value(&norm_threw(&answer)),
        expect.result.clone(),
    )?;

    // The runner calls.
    let recorded_calls = case["runnerCalls"].as_array().cloned().unwrap_or_default();
    let seen = replay.runner.calls();
    if seen.len() != expect.runner_calls {
        return Err(format!(
            "{name}: the crate ran {} calls, the recording has {} ({} expected)",
            seen.len(),
            recorded_calls.len(),
            expect.runner_calls
        ));
    }
    for (at, (args, recorded)) in seen.iter().zip(&recorded_calls).enumerate() {
        check_call(name, at, args, recorded, &replay.roots)?;
    }

    let log: Vec<String> = replay
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|line| replay.roots.normalise(line))
        .collect();
    same_case(name, "log", json!(log), json!(expect.log))?;
    same_case(
        name,
        "frames",
        Value::Array(replay.frames.on("nileSignInChanged")),
        Value::Array(expect.verdict_frames.clone()),
    )?;

    // The stores: what they hold, and what they were told, in order.
    let stored = stored_state(&replay);
    // delta nile-init-does-not-migrate-a-global-nile-config: nothing is migrated, nothing is signed in, nothing is stored.
    let migration = base_name(own_name(name, case)) == "init-migrates-global-config";
    let no_stores = json!({
        "nile_library": null,
        "nile_install_info": APPS.iter().map(|app| ((*app).to_string(), Value::Null)).collect::<serde_json::Map<_, _>>(),
        "expired": null,
    });
    let recorded_stored = if migration {
        &no_stores
    } else {
        &case["state"]["stored"]
    };
    for key in ["nile_library", "nile_install_info", "expired"] {
        let want = if key == "expired" && !migration {
            expect.expired.clone()
        } else {
            recorded_stored[key].clone()
        };
        same_case(
            name,
            &format!("state.stored.{key}"),
            stored[key].clone(),
            want,
        )?;
    }
    let mut writes = replay.writes.seen.lock().unwrap().clone();
    writes.dedup();
    let writes: Vec<Value> = writes
        .iter()
        .map(|w| replay.roots.normalise_value(w))
        .collect();
    same_case(
        name,
        "state.writes",
        Value::Array(writes),
        Value::Array(expect.writes.clone()),
    )?;

    // The files the entry wrote or removed in nile's config folder.
    let after = snapshot_files(&replay.ctx.paths.nile_config);
    let written: serde_json::Map<String, Value> = after
        .iter()
        .filter(|(rel, text)| before.get(*rel) != Some(*text))
        .map(|(rel, text)| (rel.clone(), file_value(&replay.roots, text)))
        .collect();
    let removed: Vec<Value> = before
        .keys()
        .filter(|rel| !after.contains_key(*rel))
        .map(|rel| json!(rel))
        .collect();
    let (recorded_written, recorded_removed) =
        if base_name(own_name(name, case)) == "init-migrates-global-config" {
            // delta nile-init-does-not-migrate-a-global-nile-config
            (json!({}), json!([]))
        } else {
            let files: serde_json::Map<String, Value> = case["state"]["filesWritten"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(rel, text)| {
                    (
                        rel.clone(),
                        file_value(&replay.roots, text.as_str().unwrap_or("")),
                    )
                })
                .collect();
            (Value::Object(files), case["state"]["filesRemoved"].clone())
        };
    same_case(
        name,
        "state.filesWritten",
        Value::Object(written),
        recorded_written,
    )?;
    same_case(
        name,
        "state.filesRemoved",
        Value::Array(removed),
        recorded_removed,
    )?;
    Ok(())
}

async fn replay_cases(cases: &[(String, Value)]) -> Result<usize, String> {
    let mut compared = 0;
    for (name, case) in cases {
        replay_case(name, case).await?;
        compared += 1;
    }
    Ok(compared)
}

// ---------------------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------------------

#[test]
fn the_manifest_counts_the_cases_on_disk() {
    let dir = golden_dir("library");
    let (count, floor) = manifest_of(&dir);
    assert_eq!(count, golden_cases("library").len());
    assert_eq!(floor, LIBRARY_REPLAY_FLOOR);
    assert_eq!(count, LIBRARY_REPLAY_FLOOR);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn golden_library_replays_every_case_in_one_family_at_the_manifest_floor() {
    let cases = golden_cases("library");
    let compared = replay_cases(&cases).await.unwrap_or_else(|e| panic!("{e}"));
    assert_floor("golden/library replay", compared, LIBRARY_REPLAY_FLOOR);
}

#[test]
fn deltas_json_names_the_replay_differences() {
    let bytes = std::fs::read(golden_dir("library").join("deltas.json")).expect("deltas.json");
    let file: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    let file = file.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = file.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut want = DELTAS.to_vec();
    want.sort_unstable();
    assert_eq!(
        keys, want,
        "deltas.json and the replay name the same deltas"
    );
    for (key, reason) in file {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key}: a delta carries its reason"
        );
    }
}

fn edited(case: &Value, edit: impl FnOnce(&mut Value)) -> Value {
    let mut copy = case.clone();
    edit(&mut copy);
    copy
}

#[tokio::test]
async fn a_case_with_one_field_edited_fails_naming_the_case_and_the_field() {
    let cases = golden_cases("library");
    let find = |name: &str| {
        cases
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no case {name}"))
            .1
            .clone()
    };
    let refresh = find("refresh--linux");
    let latch = find("refresh-latch-clear--linux");
    let kept = find("refresh-sync-fails--linux");
    let miss = find("install-info-miss--linux");
    let load = find("load-games--linux");
    let state = find("install-state-true--linux");
    let name = "case--x";

    let mutations: Vec<(&str, Value, &str)> = vec![
        (
            "abortId",
            edited(&refresh, |c| {
                c["runnerCalls"][0]["abortId"] = json!("nile-other")
            }),
            "abortId",
        ),
        (
            "commandParts",
            edited(&miss, |c| {
                c["runnerCalls"][0]["commandParts"][1] = json!("--other")
            }),
            "commandParts",
        ),
        (
            "result",
            edited(&load, |c| {
                c["result"]["returned"]["library"][0]["title"] = json!("Another title")
            }),
            "result",
        ),
        (
            "log",
            edited(&refresh, |c| {
                c["log"][0] = json!("INFO Nile: not what it logs")
            }),
            "log",
        ),
        (
            "frame",
            edited(&refresh, |c| {
                c["state"]["probePublished"] = json!([{ "nile": "expired" }])
            }),
            "frames",
        ),
        (
            "write",
            edited(&latch, |c| {
                // writes[0] is the `delete expired` delta nile-latch-clear-is-the-shell-owners takes out; [1] is the crate's.
                c["state"]["writes"][1]["key"] = json!("userData")
            }),
            "state.writes",
        ),
        (
            "stored list",
            edited(&state, |c| {
                c["state"]["stored"]["nile_library"][0]["is_installed"] = json!(false)
            }),
            "state.stored.nile_library",
        ),
        (
            "latch",
            // Not the latch-clear case: under delta nile-latch-clear-is-the-shell-owners its expected latch comes from the
            // seed, so the edit is made where the recording's own `expired` is compared.
            edited(&kept, |c| c["state"]["stored"]["expired"] = Value::Null),
            "state.stored.expired",
        ),
        (
            "platform",
            edited(&refresh, |c| c["platform"] = json!("darwin")),
            "runner",
        ),
    ];
    for (what, case, field) in mutations {
        let error = replay_case(name, &case)
            .await
            .expect_err(&format!("the `{what}` edit must fail"));
        assert!(
            error.contains(name) && error.contains(field),
            "the `{what}` edit failed as `{error}`, which does not name the case and `{field}`"
        );
    }
}

#[tokio::test]
async fn the_unedited_cases_those_edits_start_from_replay() {
    let cases = golden_cases("library");
    for wanted in [
        "refresh--linux",
        "refresh-latch-clear--linux",
        "refresh-sync-fails--linux",
        "install-info-miss--linux",
        "load-games--linux",
        "install-state-true--linux",
    ] {
        let (name, case) = cases
            .iter()
            .find(|(n, _)| n == wanted)
            .unwrap_or_else(|| panic!("no case {wanted}"));
        replay_case(name, case)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
    }
}
