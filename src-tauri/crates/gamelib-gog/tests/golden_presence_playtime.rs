//! The Rust replay of `golden/presence_playtime` (92-12 recorded it from the real `gogPresence`, `GOGGame` playtime and
//! achievements code, D-13, D-18): the presence set, keep-alive and delete, the playtime post, queue and drain, and the
//! achievements read and clear, through `gamelib_gog::{presence, playtime, achievements}`, in one family count at the MANIFEST floor.
//!
//! **What a case compares**, each against the recording and named in the failure: the `result`; whether it `threw`; the
//! requests (a `Replay` pins each one, its body and its headers, and fails on a left-over exchange); the runner calls (argv,
//! runner, environment, sanitizer, abort id); the `log` lines (level, prefix, text); the persisted stores the case changed (the
//! files under `gog_store` and `store_cache` that differ before and after, each against `stores.before` and `stores.after`, with
//! the order of the keys inside a queue item kept); `onlineRegistrations`; `keepAlivePending`; and the `timeline`.
//!
//! **The timeline is compared in two halves.** The recording's `http` events are put into the timeline lazily (when the next log
//! line or `advance` happens), so their place among the markers of the case (`keepalive pending=N`, `advance +N`, `online`, ...)
//! is not chronological (`presence--set--200` has its marker before its request). The events (`http ...`, `log ...`) are compared
//! in order with each other, and the markers in order with each other.
//!
//! **Time.** A case runs on tokio's paused clock, so the keep-alive's 300 s costs nothing; the engine clock is a `FixedClock` at the
//! instant the oracle's fake clock started (2026-12-11T12:00:00Z), which stamps the `__timestamp` of every cache write.
//!
//! **Recording artifacts, not deltas.** The oracle's `appInfo.version` was `0.0.0-oracle` while its `User-Agent` said `0.11.0`;
//! Rust has one version, so the recorded payload's `"version":"0.0.0-oracle"` is replayed as `"version":"0.11.0"`. The credentials
//! failure line the recording holds (`Error getting GOG credentials: Unexpected end of JSON input`) is delta
//! `gog-credentials-parse-failure-logs-length-only` of 92-15 (`golden/auth/deltas.json`): Rust names the length of the stdout it
//! parsed. A presence request is not made in the oracle's `dropCredentials` order but the timeline halves above make that moot.
//!
//! **Deltas.** `golden/presence_playtime/deltas.json` names every deliberate difference. A difference whose delta has not been
//! written yet is held in [`PENDING_DELTAS`] (the case and the facet it skips) and printed as `pending delta: <case>`.
//!
//! A comparison is proved able to fail: a case with one field edited fails naming the case and the field.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::FixedClock;
use gamelib_gog::auth::credentials;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::http::{Http, HttpFuture, Method, Replay, Request};
use gamelib_gog::parse::output::{login, Login};
use gamelib_gog::runner::{GogRunner, SeamFuture};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::{
    assert_floor, golden_cases, golden_dir, host_form, host_form_value, manifest_of, HOST_WINDOWS,
    PATH_PLACEHOLDERS,
};
use gamelib_gog::{achievements, playtime, presence};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::{Origin, StoreHost};
use gamelib_store::json::{parse as parse_ordered, to_compact_bytes, Json, Obj};
use gamelib_store::ops::Op;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const FAMILY: &str = "presence_playtime";
const APP: &str = "1000000001";
const GALAXY: &str = "<GALAXY_USER_ID>";
/// 2026-12-11T12:00:00Z: where the oracle's fake clock started (every recorded `__timestamp`).
const CLOCK_START: u64 = 1_796_990_400_000;
/// The version of every Rust request here (the recording's `User-Agent` says it).
const APP_VERSION: &str = "0.11.0";
const ORACLE_VERSION: &str = "0.0.0-oracle";
const ACHIEVEMENTS_FILE: &str = "store_cache/gog_achievements.json";

/// A difference held out of the replay until its delta is written: the case and the facet it skips. Empty when the plan is done.
const PENDING_DELTAS: &[(&str, &str)] = &[];

/// The deltas `golden/presence_playtime/deltas.json` names; the file holds exactly these.
const DELTAS: &[&str] = &[
    "gog-playtime-drain-keeps-late-sessions",
    "gog-playtime-drain-offline-skips-post",
    "gog-playtime-drain-single-flight",
    "gog-playtime-lock-expires",
    "gog-playtime-queue-never-expires",
    "gog-presence-playtime-failure-logs-status-only",
];

/// The two cases of delta `gog-playtime-drain-offline-skips-post`: Rust posts nothing for a session it finds offline.
const OFFLINE_SKIPS_POST: &[&str] = &[
    "playtime--drain--offline-flicker",
    "playtime--drain--offline-throughout",
];

/// The recorded exchanges Rust does not make (the TS made them, a delta says why).
fn ts_only_of(name: &str) -> &'static [&'static str] {
    match name {
        "playtime--drain--offline-flicker" => &["ex-1"],
        _ => &[],
    }
}

/// The case as Rust is expected to differ from it: each delta's change to what the recording says, in one place.
fn with_deltas(name: &str, case: &Value) -> Value {
    let mut case = case.clone();
    if OFFLINE_SKIPS_POST.contains(&name) {
        // Delta `gog-playtime-drain-offline-skips-post`: no POST is made, so no `http` event; and a session found offline joins
        // `failed` once (the recording has it twice), asks for no credentials and logs no failure.
        let kept: Vec<Value> = case["timeline"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| !e.as_str().is_some_and(|e| e.starts_with("http ")))
            .cloned()
            .collect();
        if name == "playtime--drain--offline-throughout" {
            let once: Vec<Value> = {
                let mut seen: Vec<Value> = Vec::new();
                for item in case["result"]["queue"].as_array().into_iter().flatten() {
                    if !seen.contains(item) {
                        seen.push(item.clone());
                    }
                }
                seen
            };
            case["result"]["queue"] = json!(once);
            case["log"] = json!([[
                "info",
                "Gog",
                "Finished posting sessions to gameplay.gog.com failed: 2"
            ]]);
            case["timeline"] = json!(["log info"]);
            // The queue ends as it began, so the file is not rewritten with different bytes.
            case["stores"] = json!({ "before": {}, "after": {} });
        } else {
            case["timeline"] = json!(kept);
        }
    }
    case
}

fn pending(name: &str, facet: &str) -> bool {
    PENDING_DELTAS
        .iter()
        .any(|(case, skipped)| *case == name && (*skipped == facet || *skipped == "all"))
}

// ---------------------------------------------------------------------------------------------------------
// The trace, the log sink and the scripted runner
// ---------------------------------------------------------------------------------------------------------

/// The case's events and markers in the recording's own words, in order.
#[derive(Default)]
struct Trace {
    events: Mutex<Vec<String>>,
}

impl Trace {
    fn note(&self, event: impl Into<String>) {
        self.events.lock().unwrap().push(event.into());
    }

    fn all(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }
}

type LogEntry = (String, String, String);

/// The general log: every line as `(level, prefix, text)`, noted in the trace as `log <level>`.
struct Recorder {
    lines: Mutex<Vec<LogEntry>>,
    trace: Arc<Trace>,
}

impl LaunchLogSink for Recorder {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, _batches: Vec<TargetBatch>) {}

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        let level = level.as_str().to_lowercase();
        self.trace.note(format!("log {level}"));
        self.lines
            .lock()
            .unwrap()
            .push((level, prefix.as_str().to_string(), msg.to_string()));
    }
}

/// A [`GogRunner`] that records every call and answers the scripted reply the way `callRunner` settles one.
struct Script {
    replies: Mutex<VecDeque<i64>>,
    calls: Mutex<Vec<RunnerCallArgs>>,
}

impl GogRunner for Script {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        _sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            self.calls.lock().unwrap().push(args);
            let code = self.replies.lock().unwrap().pop_front();
            let (error, stderr) = match code {
                None => (
                    Some("no scripted reply".to_string()),
                    "no scripted reply".to_string(),
                ),
                Some(0) => (None, String::new()),
                Some(code) => {
                    let message = format!("Process exited with code {code}");
                    (Some(message.clone()), message)
                }
            };
            ExecResult {
                stdout: String::new(),
                stderr,
                full_command: String::new(),
                error,
                abort: None,
            }
        })
    }
}

/// `Replay` that notes each request in the recording's timeline words (`http POST <host><path>`).
struct TracingHttp {
    inner: Arc<Replay>,
    trace: Arc<Trace>,
}

impl Http for TracingHttp {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        let method = match request.method {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Delete => "DELETE",
            _ => "OTHER",
        };
        let target = request.url.trim_start_matches("https://");
        let target = target.split('?').next().unwrap_or(target);
        self.trace.note(format!("http {method} {target}"));
        self.inner.send(request)
    }
}

/// The first request fires the shutdown token and never answers: the TS case where the first post rejects.
struct CancelOnFirst {
    inner: Arc<dyn Http>,
    shutdown: Shutdown,
    fired: AtomicBool,
}

impl Http for CancelOnFirst {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        if self.fired.swap(true, Ordering::SeqCst) {
            return self.inner.send(request);
        }
        let token = self.shutdown.token();
        Box::pin(async move {
            token.cancel();
            std::future::pending().await
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------------------

fn write_bundled_gogdl(public: &Path) {
    let arch = if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "other"
    };
    let dir = public.join("bin").join(arch).join("darwin").join("gogdl");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("gogdl"), b"").unwrap();
}

struct Roots {
    home: PathBuf,
    config: PathBuf,
    bin: PathBuf,
}

impl Roots {
    fn normalise(&self, text: &str) -> String {
        let arch = if cfg!(target_arch = "x86_64") {
            "x64"
        } else {
            "arm64"
        };
        let mut out = text.to_string();
        for (real, placeholder) in [
            (&self.config, "<CONFIG>"),
            (&self.bin, "<BIN>"),
            (&self.home, "<HOME>"),
        ] {
            out = out.replace(real.to_string_lossy().as_ref(), placeholder);
        }
        // A runner folder built with Windows separators names the same folder (`host_form` settles the rest).
        out.replace(&format!("<BIN>/{arch}"), "<BIN>/<ARCH>")
            .replace(&format!("<BIN>\\{arch}"), "<BIN>/<ARCH>")
    }
}

struct Rig {
    _root: tempfile::TempDir,
    ctx: GogCtx,
    host: RunnerHost,
    trace: Arc<Trace>,
    recorder: Arc<Recorder>,
    replay: Arc<Replay>,
    runner: Arc<Script>,
    clock: Arc<FixedClock>,
    roots: Roots,
    user_data: PathBuf,
    app_folder: PathBuf,
    registrations: Mutex<usize>,
}

/// The exchanges of a case as a `Replay` reads them: each recorded body in a file beside the list. The recorded payload's oracle
/// version is Rust's (see the file's header).
fn replay_of(
    name: &str,
    case: &Value,
    dir: &Path,
    ts_only: &[&str],
) -> Result<Arc<Replay>, String> {
    let mut exchanges = Vec::new();
    for exchange in case["http"]
        .as_array()
        .ok_or_else(|| format!("{name}: http"))?
    {
        let mut item = exchange.clone();
        let id = exchange["id"].as_str().ok_or("an exchange id")?;
        if let Some(body) = exchange["request"]["body"].as_str() {
            item["request"]["body"] = json!(body.replace(
                &format!("\"version\":\"{ORACLE_VERSION}\""),
                &format!("\"version\":\"{APP_VERSION}\"")
            ));
        }
        if let Some(body) = exchange["response"]["body"].as_str() {
            let file = format!("{id}.body");
            std::fs::write(dir.join(&file), body).map_err(|e| e.to_string())?;
            item["response"]["bodyFile"] = json!(file);
            item["response"]
                .as_object_mut()
                .ok_or("response")?
                .remove("body");
        }
        exchanges.push(item);
    }
    std::fs::write(
        dir.join("exchanges.json"),
        serde_json::to_vec(&exchanges).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Replay::from_case(dir)
        .map(|replay| Arc::new(replay.with_ts_only(ts_only)))
        .map_err(|e| format!("{name}: http: {e}"))
}

fn launch_ctx(
    app: &Path,
    user_data: &Path,
    public: PathBuf,
    clock: Arc<FixedClock>,
    online: bool,
    shutdown: Shutdown,
    recorder: Arc<Recorder>,
) -> Arc<LaunchCtx> {
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            clock,
            EnginePlatform::Mac,
            EnginePaths {
                app_folder: app.to_path_buf(),
                user_data: user_data.to_path_buf(),
                tools_path: app.join("tools"),
                user_home: app.join("home"),
                temp: app.join("temp"),
            },
            shutdown.clone(),
        )
        .with_online(online),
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
        InfoPlatform::Mac,
        InfoPaths {
            app_folder: app.to_path_buf(),
            user_data: user_data.to_path_buf(),
            temp: app.join("temp"),
            public_dir: Some(public),
        },
        APP_VERSION.to_string(),
        shutdown,
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder))
}

fn write_settings(app: &Path, settings: &Value) -> Result<(), String> {
    let document = json!({ "version": "v0", "defaultSettings": settings });
    std::fs::write(app.join("config.json"), document.to_string()).map_err(|e| e.to_string())
}

fn read_settings(app: &Path) -> Value {
    std::fs::read_to_string(app.join("config.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map_or_else(|| json!({}), |doc| doc["defaultSettings"].clone())
}

fn user_data_value() -> Json {
    let mut data = Obj::new();
    data.insert_js("userId", Json::Str("<USER_ID>".to_string()));
    data.insert_js("username", Json::Str("<USERNAME>".to_string()));
    data.insert_js("galaxyUserId", Json::Str(GALAXY.to_string()));
    Json::Obj(data)
}

/// The oracle's cached credentials: sentinel tokens and the placeholder user id.
fn seed_credentials(ctx: &GogCtx) -> Result<(), String> {
    let Login::Accepted(data) = login(
        r#"{"access_token": "gamelib-oracle-access-token", "refresh_token": "gamelib-oracle-refresh-token", "user_id": "<USER_ID>", "expires_in": 3600}"#,
    ) else {
        return Err("the credentials text is accepted".to_string());
    };
    credentials::seed_from_login(ctx, &data);
    Ok(())
}

fn build_rig(name: &str, case: &Value, ordered: &Json) -> Result<Rig, String> {
    let seed = &case["input"]["seed"];
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let home = root.path().join("home");
    let app = root.path().join("app");
    let public = root.path().join("public");
    let user_data = home.join("Library/Application Support/GameLib");
    for dir in [&home, &app, &public, &user_data] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_bundled_gogdl(&public);
    let paths = GogPaths::derive(&app, &user_data, &root.path().join("tools"));
    let roots = Roots {
        home: home.clone(),
        config: paths.gogdl_config_root.clone(),
        bin: public.join("bin"),
    };
    let trace = Arc::new(Trace::default());
    let recorder = Arc::new(Recorder {
        lines: Mutex::new(Vec::new()),
        trace: trace.clone(),
    });
    let clock = Arc::new(FixedClock::new(CLOCK_START));
    let rig_clock = clock.clone();
    let shutdown = Shutdown::new();
    let online = seed["online"] != false;
    let replies: VecDeque<i64> = case["reply"]
        .as_array()
        .ok_or_else(|| format!("{name}: reply"))?
        .iter()
        .map(|reply| reply["exit"]["code"].as_i64().unwrap_or(0))
        .collect();
    let runner = Arc::new(Script {
        replies: Mutex::new(replies),
        calls: Mutex::new(Vec::new()),
    });
    let http_dir = root.path().join("http");
    std::fs::create_dir_all(&http_dir).map_err(|e| e.to_string())?;
    let replay = replay_of(name, case, &http_dir, ts_only_of(name))?;
    let tracing: Arc<dyn Http> = Arc::new(TracingHttp {
        inner: replay.clone(),
        trace: trace.clone(),
    });
    let http: Arc<dyn Http> = if name == "playtime--drain--throw" {
        Arc::new(CancelOnFirst {
            inner: tracing,
            shutdown: shutdown.clone(),
            fired: AtomicBool::new(false),
        })
    } else {
        tracing
    };
    let ctx = GogCtx::new(
        launch_ctx(
            &app,
            &user_data,
            public,
            clock,
            online,
            shutdown,
            recorder.clone(),
        ),
        paths,
        Platform::Mac,
    )
    .with_runner(runner.clone())
    .with_http(http);
    write_settings(&app, &seed["settings"])?;
    // The seed: a signed-in user (`isLoggedIn` and `userData`), cached credentials, and what the case's input says is queued.
    if seed["signedIn"] != false {
        let config = store(&ctx, GogStore::Config).map_err(|_| "no config store")?;
        config
            .set("isLoggedIn", Json::Bool(true))
            .map_err(|e| e.to_string())?;
        config
            .set("userData", user_data_value())
            .map_err(|e| e.to_string())?;
    }
    if seed["credentials"] == "cached" {
        seed_credentials(&ctx)?;
    }
    let queue = cache(&ctx, GogCache::PlaytimeSyncQueue).map_err(|_| "no queue cache")?;
    for key in ["queue", "alreadyQueued"] {
        if let Some(items) = ordered
            .get("input")
            .and_then(|input| input.get(key))
            .filter(|v| v.as_array().is_some())
        {
            queue
                .set(GALAXY, items.clone())
                .map_err(|e| e.to_string())?;
        }
    }
    if case["input"]["lock"] == true {
        queue
            .set("lock", Json::Arr(Vec::new()))
            .map_err(|e| e.to_string())?;
    }
    seed_achievements(name, case, ordered, &ctx)?;
    Ok(Rig {
        _root: root,
        ctx,
        host: RunnerHost::default(),
        trace,
        recorder,
        replay,
        runner,
        clock: rig_clock,
        roots,
        user_data,
        app_folder: app,
        registrations: Mutex::new(0),
    })
}

/// The achievements the case starts with: a cached game's list is the answer the recording gave, and the clear cases' stores are
/// the recorded `stores.before`.
fn seed_achievements(name: &str, case: &Value, ordered: &Json, ctx: &GogCtx) -> Result<(), String> {
    let store = cache(ctx, GogCache::Achievements).map_err(|_| "no achievements cache")?;
    let seed = |key: &str, list: &Json| store.set(key, list.clone()).map_err(|e| e.to_string());
    match &case["input"]["cached"] {
        Value::Bool(true) => seed(APP, ordered.get("result").ok_or("result")?)?,
        Value::Array(apps) => {
            let before = recorded_store("before", ACHIEVEMENTS_FILE, ordered);
            for app in apps {
                let app = app.as_str().ok_or("a cached app")?;
                let list = before.get(app).ok_or_else(|| {
                    format!("{name}: stores.before has no achievements entry for {app}")
                })?;
                seed(app, list)?;
            }
        }
        _ => {}
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// Snapshots
// ---------------------------------------------------------------------------------------------------------

fn walk(dir: &Path, base: &str, out: &mut BTreeMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let full = entry.path();
        let relative = format!("{base}/{}", entry.file_name().to_string_lossy());
        if full.is_dir() {
            walk(&full, &relative, out);
        } else if let Ok(text) = std::fs::read_to_string(&full) {
            out.insert(relative, text);
        }
    }
}

/// The text of every file under the two store folders, by path relative to the user-data folder.
fn snapshot(user_data: &Path) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    for dir in ["gog_store", "store_cache"] {
        walk(&user_data.join(dir), dir, &mut files);
    }
    files
}

/// `value`'s compact text in the host's form (D-15): a path after a placeholder is read with `/` only, so a darwin
/// recording replayed on a Windows host compares equal. The identity on macOS and Linux.
fn compact_host_form(value: &Json) -> String {
    host_form(
        &String::from_utf8_lossy(&to_compact_bytes(value)),
        PATH_PLACEHOLDERS,
        HOST_WINDOWS,
    )
}

/// `a` and `b` are the same document: every top-level key holds the same bytes (so the order of the keys inside a value counts), the
/// order of the top-level keys is the store's own. Both sides are read through the host form first.
fn same_file(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Obj(x), Json::Obj(y)) => {
            x.len() == y.len()
                && x.iter().all(|(key, value)| {
                    y.get(key)
                        .is_some_and(|other| compact_host_form(value) == compact_host_form(other))
                })
        }
        _ => compact_host_form(a) == compact_host_form(b),
    }
}

fn file_json(text: Option<&String>) -> Json {
    text.and_then(|text| parse_ordered(text.as_bytes()).ok())
        .unwrap_or(Json::Null)
}

/// Both sides go through `host_form_value` first (D-15, windows-latest run 49049417490): the recordings are darwin and
/// linux runs, replayed on every host, and on a Windows host the crate joins with `\` where the recording has `/`. On
/// macOS and Linux `host_form_value` is the identity, so those legs stay byte-exact.
fn same(name: &str, field: &str, got: Value, recorded: Value) -> Result<(), String> {
    let got = host_form_value(&got, PATH_PLACEHOLDERS, HOST_WINDOWS);
    let recorded = host_form_value(&recorded, PATH_PLACEHOLDERS, HOST_WINDOWS);
    if got == recorded {
        Ok(())
    } else {
        Err(format!(
            "{name}: {field}: Rust has {got}, the recording has {recorded}"
        ))
    }
}

/// What a runner call was handed, against what the recording has.
fn check_call(
    name: &str,
    at: usize,
    args: &RunnerCallArgs,
    recorded: &Value,
    roots: &Roots,
) -> Result<(), String> {
    let field = |f: &str| format!("runnerCalls[{at}].{f}");
    let words: Vec<String> = args
        .command_parts
        .iter()
        .map(|w| roots.normalise(w))
        .collect();
    same(
        name,
        &field("commandParts"),
        json!(words),
        recorded["commandParts"].clone(),
    )?;
    let runner = &args.runner;
    same(
        name,
        &field("runner"),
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
    same(
        name,
        &field("env"),
        Value::Array(env),
        recorded["env"].clone(),
    )?;
    let sanitizer = match args.log_sanitizer {
        Some(LogSanitizer::GogAuth) => json!("gogAuth"),
        None => Value::Null,
        Some(_) => json!("another sanitizer"),
    };
    same(
        name,
        &field("logSanitizer"),
        sanitizer,
        recorded.get("logSanitizer").cloned().unwrap_or(Value::Null),
    )?;
    same(
        name,
        &field("abortId"),
        json!(args.abort_id),
        recorded.get("abortId").cloned().unwrap_or(Value::Null),
    )?;
    same(
        name,
        &field("observe"),
        json!(args.observe),
        json!(recorded["observe"].as_bool().unwrap_or(false)),
    )?;
    same(
        name,
        &field("skipErrorHandler"),
        json!(args.skip_error_handler),
        json!(recorded["skipErrorHandler"].as_bool().unwrap_or(false)),
    )?;
    if args.spawn_class != SpawnClassArg::Helper {
        return Err(format!("{name}: {}: not a helper", field("spawnClass")));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// The drivers (the oracle's `run` of each case)
// ---------------------------------------------------------------------------------------------------------

/// What a case's calls answered.
struct Driven {
    result: Value,
    /// Whether the entry did not complete (the TS threw).
    threw: bool,
}

/// Lets every task that is ready run (a spawned keep-alive, a request that answers at once).
async fn settle() {
    for _ in 0..40 {
        tokio::task::yield_now().await;
    }
}

impl Rig {
    fn note_keep_alive(&self) {
        let pending = usize::from(self.ctx.presence().keep_alive_armed());
        self.trace.note(format!("keepalive pending={pending}"));
    }

    async fn set(&self) {
        presence::set_presence(&self.ctx, &self.host).await;
        settle().await;
    }

    async fn delete(&self, force: bool) {
        presence::delete_presence(&self.ctx, &self.host, force).await;
        settle().await;
    }

    async fn advance(&self, ms: u64) {
        self.trace.note(format!("advance +{ms}"));
        tokio::time::advance(Duration::from_millis(ms)).await;
        settle().await;
    }

    fn set_online(&self, online: bool) {
        self.trace.note(if online { "online" } else { "offline" });
        self.ctx.launch.engine.set_online(online);
    }

    /// A change of one global setting, through the same store the engine reads them from.
    fn set_setting(&self, key: &str, value: Value) -> Result<(), String> {
        let mut settings = read_settings(&self.app_folder);
        settings[key] = value;
        let doc = self
            .ctx
            .launch
            .engine
            .host
            .open_doc("settings/global", self.app_folder.join("config.json"))
            .map_err(|e| e.to_string())?;
        let Json::Obj(document) =
            Json::from(json!({ "version": "v0", "defaultSettings": settings }))
        else {
            return Err("the settings document is an object".to_string());
        };
        doc.apply(Op::Replace(document), Origin::Rust)
            .map(|_| ())
            .map_err(|e| format!("{e:?}"))
    }

    fn register(&self) {
        self.trace.note("online-callback registered");
        *self.registrations.lock().unwrap() += 1;
    }

    fn queue_state(&self) -> Result<Value, String> {
        let queue = cache(&self.ctx, GogCache::PlaytimeSyncQueue).map_err(|_| "no queue cache")?;
        let items = queue.get(GALAXY, Json::Arr(Vec::new()));
        Ok(json!({ "queue": items.to_value(), "lock": queue.has("lock") }))
    }

    /// The recorded `state <json>` marker of a drain that threw, with the queue's keys in the order JavaScript printed them.
    fn state_marker(&self) -> Result<String, String> {
        let queue = cache(&self.ctx, GogCache::PlaytimeSyncQueue).map_err(|_| "no queue cache")?;
        let items = queue.get(GALAXY, Json::Arr(Vec::new()));
        let text = String::from_utf8(to_compact_bytes(&items)).map_err(|e| e.to_string())?;
        Ok(format!(
            "state {{\"queue\":{text},\"lock\":{}}}",
            queue.has("lock")
        ))
    }
}

async fn drive(rig: &Rig, name: &str, case: &Value) -> Result<Driven, String> {
    let ctx = &rig.ctx;
    let host = &rig.host;
    let done = |result: Value| {
        Ok(Driven {
            result,
            threw: false,
        })
    };
    match name {
        // --- presence: set -----------------------------------------------------------------------
        "presence--set--204-without-game"
        | "presence--set--200"
        | "presence--set--failure-500"
        | "presence--set--failure-network"
        | "presence--set--guard-disable-presence"
        | "presence--set--guard-disable-playtime-sync"
        | "presence--set--guard-logged-out"
        | "presence--set--guard-offline"
        | "presence--set--guard-no-credentials" => {
            rig.set().await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        "presence--set--204-with-game" => {
            ctx.presence().set_current_game(APP);
            rig.set().await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        // --- presence: the keep-alive --------------------------------------------------------------
        "presence--keepalive--armed-once" => {
            rig.set().await;
            rig.set().await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        "presence--keepalive--tick" => {
            rig.set().await;
            rig.advance(299_999).await;
            rig.advance(1).await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        "presence--keepalive--tick-offline" => {
            rig.set().await;
            rig.set_online(false);
            rig.advance(300_000).await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        "presence--keepalive--rearm-after-delete" => {
            rig.set().await;
            rig.delete(false).await;
            rig.note_keep_alive();
            rig.set().await;
            rig.note_keep_alive();
            rig.advance(300_000).await;
            done(Value::Null)
        }
        // --- presence: delete ----------------------------------------------------------------------
        "presence--delete--quit" | "presence--delete--failure" => {
            rig.set().await;
            if name == "presence--delete--quit" {
                rig.note_keep_alive();
            }
            rig.delete(false).await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        "presence--delete--not-armed" => {
            rig.delete(false).await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        "presence--delete--force-past-disabled" => {
            rig.delete(true).await;
            done(Value::Null)
        }
        "presence--delete--guard-disable-playtime-sync"
        | "presence--delete--guard-disable-presence"
        | "presence--delete--guard-logged-out"
        | "presence--delete--guard-offline"
        | "presence--delete--guard-no-credentials" => {
            rig.set().await;
            rig.note_keep_alive();
            match name {
                "presence--delete--guard-disable-playtime-sync" => {
                    rig.set_setting("disablePlaytimeSync", json!(true))?
                }
                "presence--delete--guard-disable-presence" => {
                    rig.set_setting("disableGOGPresence", json!(true))?
                }
                "presence--delete--guard-logged-out" => store(ctx, GogStore::Config)
                    .map_err(|_| "no config store")?
                    .set("isLoggedIn", Json::Bool(false))
                    .map_err(|e| e.to_string())?,
                "presence--delete--guard-offline" => rig.set_online(false),
                _ => {
                    rig.trace.note("credentials dropped");
                    credentials::clear(ctx);
                }
            }
            rig.delete(false).await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        // --- presence: the settings listener, the hooks and the boot -----------------------------------
        "presence--setting--disable-on" => {
            rig.set().await;
            rig.set_setting("disableGOGPresence", json!(true))?;
            presence::setting_changed(ctx, host, true).await;
            settle().await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        "presence--setting--disable-off" => {
            rig.set_setting("disableGOGPresence", json!(false))?;
            presence::setting_changed(ctx, host, false).await;
            settle().await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        "presence--hook--set-game" | "presence--hook--clear-game" => {
            presence::hook_set_presence(ctx, host, APP).await;
            if name == "presence--hook--clear-game" {
                presence::hook_clear_presence(ctx, host).await;
            }
            settle().await;
            rig.note_keep_alive();
            done(json!({ "currentGame": ctx.presence().current_game() }))
        }
        "presence--boot--when-online" => {
            rig.register();
            presence::set_when_online(ctx, host).await;
            settle().await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        "presence--boot--offline-then-online" => {
            rig.register();
            presence::set_when_online(ctx, host).await;
            settle().await;
            rig.note_keep_alive();
            rig.set_online(true);
            presence::on_online(ctx, host).await;
            settle().await;
            rig.note_keep_alive();
            done(Value::Null)
        }
        // --- playtime ----------------------------------------------------------------------------------
        _ if name.starts_with("playtime--update--") => {
            let input = &case["input"];
            let (start, end) = (
                input["start"].as_str().ok_or("input.start")?,
                input["end"].as_str().ok_or("input.end")?,
            );
            playtime::update_gog_playtime(ctx, host, APP, start, end)
                .await
                .map_err(|category| format!("{name}: the update answered {category}"))?;
            if ctx.presence().playtime_drain_owed() {
                rig.register();
            }
            done(Value::Null)
        }
        // The TS dropped the connection for one check; Rust reads the connection once per session, so the drain runs offline.
        "playtime--drain--offline-flicker" => {
            rig.trace.note("offline for one check");
            ctx.launch.engine.set_online(false);
            playtime::drain(ctx, host).await;
            done(rig.queue_state()?)
        }
        "playtime--drain--sync-when-online" | "playtime--drain--sync-when-online-disabled" => {
            if playtime::drain_when_online(ctx, host).await {
                rig.register();
            }
            done(rig.queue_state()?)
        }
        "playtime--drain--stranded-lock-boot-clear" => {
            playtime::clear_stranded_lock(ctx);
            done(rig.queue_state()?)
        }
        // The TS threw, so it answered nothing and the case recorded the queue's state in a `state` marker: Rust's cancelled drain
        // answers nothing either, and its marker is the queue as it was left.
        "playtime--drain--throw" => {
            let end = playtime::drain(ctx, host).await;
            rig.trace.note(rig.state_marker()?);
            Ok(Driven {
                result: Value::Null,
                threw: end == playtime::DrainEnd::Cancelled,
            })
        }
        _ if name.starts_with("playtime--drain--") => {
            playtime::drain(ctx, host).await;
            done(rig.queue_state()?)
        }
        _ if name.starts_with("playtime--get--") => {
            let answer = playtime::get_playtime(ctx, host, APP).await;
            done(answer.unwrap_or(Value::Null))
        }
        // --- achievements --------------------------------------------------------------------------------
        _ if name.starts_with("achievements--fetch--") => {
            let lang = case["input"]["lang"].as_str();
            done(
                achievements::achievements(ctx, host, APP, lang)
                    .await
                    .to_value(),
            )
        }
        "achievements--clear--one" => {
            achievements::clear(ctx, Some(APP));
            done(Value::Null)
        }
        "achievements--clear--all" => {
            achievements::clear(ctx, None);
            done(Value::Null)
        }
        other => Err(format!("{other}: no driver for this case")),
    }
}

// ---------------------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------------------

fn recorded_logs(case: &Value) -> Result<Vec<LogEntry>, String> {
    case["log"]
        .as_array()
        .ok_or("log")?
        .iter()
        .map(|line| {
            let text = |i: usize| line[i].as_str().unwrap_or_default().to_string();
            Ok((text(0), text(1), text(2)))
        })
        .collect()
}

/// The recorded lines with the deltas applied: the credentials failure line says the length of the stdout it parsed (92-15's
/// delta `gog-credentials-parse-failure-logs-length-only`; the scripted failing run printed nothing).
fn expected_logs(case: &Value) -> Result<Vec<LogEntry>, String> {
    Ok(recorded_logs(case)?
        .into_iter()
        .map(|(level, prefix, text)| {
            // Delta `gog-presence-playtime-failure-logs-status-only`: the TS logged the transport's own message for a request with
            // no response (`connect ECONNREFUSED oracle.invalid:443`); Rust logs axios's category for it, as it does for a status.
            if text.starts_with("Failed to set gog presence connect ")
                && text.contains("ECONNREFUSED")
            {
                return (
                    level,
                    prefix,
                    "Failed to set gog presence Network Error".to_string(),
                );
            }
            if text == "Error getting GOG credentials: Unexpected end of JSON input" {
                return (
                    level,
                    prefix,
                    "Error getting GOG credentials: stdoutLength: 0".to_string(),
                );
            }
            (level, prefix, text)
        })
        .collect())
}

fn is_event(entry: &str) -> bool {
    entry.starts_with("http ") || entry.starts_with("log ")
}

fn plain_url(text: &str) -> String {
    text.replace("%3C", "<").replace("%3E", ">")
}

/// The recorded `stores.before` / `stores.after` entry of `file`, ordered, `Null` for a file that was not there.
fn recorded_store(which: &str, file: &str, ordered: &Json) -> Json {
    ordered
        .get("stores")
        .and_then(|stores| stores.get(which))
        .and_then(|files| files.get(file))
        .cloned()
        .unwrap_or(Json::Null)
}

async fn replay_case(name: &str, recorded: &Value) -> Result<(), String> {
    let case = &with_deltas(name, recorded);
    // The recorded stores with their keys in the recording's order; an edited case (the proof a comparison can fail) has none.
    let ordered = std::fs::read(golden_dir(FAMILY).join(format!("{name}.json")))
        .ok()
        .and_then(|bytes| parse_ordered(&bytes).ok())
        .filter(|file| file.to_value() == *case)
        .unwrap_or_else(|| Json::from(case.clone()));
    let rig = build_rig(name, case, &ordered)?;
    let before = snapshot(&rig.user_data);
    let driven = drive(&rig, name, case).await;
    let armed = usize::from(rig.ctx.presence().keep_alive_armed());
    // Ends the keep-alive task of the case.
    rig.ctx.shutdown().token().cancel();
    settle().await;
    let driven = driven?;
    let after = snapshot(&rig.user_data);

    if !pending(name, "result") {
        same(
            name,
            "result",
            driven.result.clone(),
            case["result"].clone(),
        )?;
    }
    if !pending(name, "threw") {
        same(
            name,
            "threw",
            json!(driven.threw),
            json!(!case["threw"].is_null()),
        )?;
    }
    if !pending(name, "http") {
        rig.replay
            .finish()
            .map_err(|e| format!("{name}: http: {e}"))?;
    }
    let calls = rig.runner.calls.lock().unwrap().clone();
    let recorded_calls = case["runnerCalls"].as_array().ok_or("runnerCalls")?;
    same(
        name,
        "runnerCalls (count)",
        json!(calls.len()),
        json!(recorded_calls.len()),
    )?;
    for (at, (call, recorded)) in calls.iter().zip(recorded_calls).enumerate() {
        check_call(name, at, call, recorded, &rig.roots)?;
    }
    if !pending(name, "log") {
        let got: Vec<LogEntry> = rig.recorder.lines.lock().unwrap().clone();
        same(name, "log", json!(got), json!(expected_logs(case)?))?;
    }
    // The stores the case changed.
    if !pending(name, "stores") {
        let only_achievements = name == "achievements--clear--all";
        let mut changed: Vec<String> = before
            .keys()
            .chain(after.keys())
            .filter(|file| before.get(*file) != after.get(*file))
            .filter(|file| !only_achievements || file.as_str() == ACHIEVEMENTS_FILE)
            .cloned()
            .collect();
        changed.sort();
        changed.dedup();
        let mut recorded: Vec<String> = ["before", "after"]
            .iter()
            .flat_map(|which| {
                case["stores"][which]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(file, _)| file.clone())
            })
            .filter(|file| !only_achievements || file == ACHIEVEMENTS_FILE)
            .collect();
        recorded.sort();
        recorded.dedup();
        same(
            name,
            "stores (changed files)",
            json!(changed),
            json!(recorded),
        )?;
        for file in &changed {
            for (which, snap) in [("before", &before), ("after", &after)] {
                let want = recorded_store(which, file, &ordered);
                let got = file_json(snap.get(file));
                if !same_file(&got, &want) {
                    return Err(format!(
                        "{name}: stores.{which}[{file}]: Rust has {}, the recording has {}",
                        got.to_value(),
                        want.to_value()
                    ));
                }
            }
        }
    }
    same(
        name,
        "onlineRegistrations",
        json!(*rig.registrations.lock().unwrap()),
        case["onlineRegistrations"].clone(),
    )?;
    same(
        name,
        "keepAlivePending",
        json!(armed),
        case["keepAlivePending"].clone(),
    )?;
    if !pending(name, "timeline") {
        let got = rig.trace.all();
        let recorded: Vec<String> = case["timeline"]
            .as_array()
            .ok_or("timeline")?
            .iter()
            .map(|e| plain_url(e.as_str().unwrap_or_default()))
            .collect();
        let events = |list: &[String]| -> Vec<String> {
            list.iter().filter(|e| is_event(e)).cloned().collect()
        };
        let markers = |list: &[String]| -> Vec<String> {
            list.iter().filter(|e| !is_event(e)).cloned().collect()
        };
        let got: Vec<String> = got.iter().map(|e| plain_url(e)).collect();
        same(
            name,
            "timeline (events)",
            json!(events(&got)),
            json!(events(&recorded)),
        )?;
        same(
            name,
            "timeline (markers)",
            json!(markers(&got)),
            json!(markers(&recorded)),
        )?;
    }
    Ok(())
}

type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

fn run_all<'a>(cases: &'a [(String, Value)]) -> BoxFut<'a, Result<usize, String>> {
    Box::pin(async move {
        let mut compared = 0;
        for (name, case) in cases {
            replay_case(name, case).await?;
            for (pending_case, facet) in PENDING_DELTAS {
                if pending_case == name {
                    println!("pending delta: {name} ({facet})");
                }
            }
            compared += 1;
        }
        Ok(compared)
    })
}

#[tokio::test(start_paused = true)]
async fn every_presence_playtime_case_replays_at_the_floor() {
    let cases = golden_cases(FAMILY);
    let (count, floor) = manifest_of(&golden_dir(FAMILY));
    assert_eq!(cases.len(), count, "MANIFEST count");
    let compared = run_all(&cases).await.unwrap_or_else(|e| panic!("{e}"));
    assert_floor("presence_playtime", compared, floor);
}

#[test]
fn the_deltas_file_names_exactly_the_deltas_the_replay_knows() {
    let text = std::fs::read_to_string(golden_dir(FAMILY).join("deltas.json")).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    let mut keys: Vec<&str> = file
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    let mut known: Vec<&str> = DELTAS.to_vec();
    known.sort_unstable();
    assert_eq!(keys, known);
}

/// A comparison that cannot fail proves nothing: a case with one field edited fails, naming the case and the field.
#[tokio::test(start_paused = true)]
async fn a_one_field_edit_fails_naming_the_case_and_the_field() {
    let cases = golden_cases(FAMILY);
    let case_of = |name: &str| {
        cases
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, c)| c.clone())
            .unwrap()
    };
    let name = "presence--set--204-without-game";
    let good = case_of(name);
    replay_case(name, &good).await.unwrap();

    let mut edited = good.clone();
    edited["log"][0][2] = json!("GOG presence set!");
    let error = replay_case(name, &edited).await.unwrap_err();
    assert!(error.contains(name) && error.contains("log"), "{error}");

    let mut edited = good.clone();
    edited["http"][0]["request"]["body"] = json!("{}");
    let error = replay_case(name, &edited).await.unwrap_err();
    assert!(error.contains("http"), "{error}");

    let mut edited = good;
    edited["keepAlivePending"] = json!(0);
    let error = replay_case(name, &edited).await.unwrap_err();
    assert!(
        error.contains(name) && error.contains("keepAlivePending"),
        "{error}"
    );

    let name = "playtime--drain--partial";
    let mut edited = case_of(name);
    edited["stores"]["after"]["store_cache/gog_playtime_sync_queue.json"]["<GALAXY_USER_ID>"][0]
        ["time"] = json!(6);
    let error = replay_case(name, &edited).await.unwrap_err();
    assert!(error.contains(name) && error.contains("stores"), "{error}");
}

// ---------------------------------------------------------------------------------------------------------
// The deltas no recording shows
// ---------------------------------------------------------------------------------------------------------

/// The minutes a cache entry lives (`gog_playtime_sync_queue`, the default of `CacheStore`).
const LIFESPAN_MIN: u64 = 360;

/// A drain case of one queued session, one 201 exchange and (when `lock`) a lock, built from `playtime--drain--all-posted`
/// and `playtime--drain--lock-held`.
fn one_session_case(lock: bool) -> Value {
    let cases = golden_cases(FAMILY);
    let posted = cases
        .iter()
        .find(|(n, _)| n == "playtime--drain--all-posted")
        .map(|(_, c)| c.clone())
        .unwrap();
    let mut case = posted;
    let first = case["input"]["queue"][0].clone();
    case["input"]["queue"] = json!([first]);
    case["input"]["lock"] = json!(lock);
    let exchange = case["http"][0].clone();
    case["http"] = json!([exchange]);
    case
}

fn rig_of(case: &Value) -> Rig {
    build_rig("unit", case, &Json::from(case.clone())).unwrap()
}

/// Moves time on by `minutes` and gives the session back its queue and the sign-in its credentials, as a run that has gone on
/// for that long would have: only the entry under test is as old as the clock says.
fn age(rig: &Rig, minutes: u64, case: &Value, requeue: bool) {
    rig.clock.advance(minutes * 60_000);
    seed_credentials(&rig.ctx).unwrap();
    if requeue {
        cache(&rig.ctx, GogCache::PlaytimeSyncQueue)
            .unwrap()
            .set(GALAXY, Json::from(case["input"]["queue"].clone()))
            .unwrap();
    }
}

/// Delta `gog-playtime-lock-expires`: a lock older than the cache's lifespan no longer blocks the drain, and a younger one does.
#[tokio::test(start_paused = true)]
async fn a_lock_older_than_the_lifespan_no_longer_blocks_the_drain() {
    let case = one_session_case(true);

    let young = rig_of(&case);
    age(&young, LIFESPAN_MIN - 1, &case, true);
    assert_eq!(
        playtime::drain(&young.ctx, &young.host).await,
        playtime::DrainEnd::Skipped
    );
    assert!(cache(&young.ctx, GogCache::PlaytimeSyncQueue)
        .unwrap()
        .has("lock"));

    let old = rig_of(&case);
    age(&old, LIFESPAN_MIN + 1, &case, true);
    assert_eq!(
        playtime::drain(&old.ctx, &old.host).await,
        playtime::DrainEnd::Finished
    );
    old.replay.finish().unwrap();
    assert!(!cache(&old.ctx, GogCache::PlaytimeSyncQueue)
        .unwrap()
        .has("lock"));
    assert_eq!(
        old.queue_state().unwrap(),
        json!({ "queue": [], "lock": false })
    );
}

/// The boot clears a lock whatever its age: `clearStrandedPlaytimeSyncLock` has no sync in flight to protect.
#[tokio::test(start_paused = true)]
async fn the_boot_clears_a_lock_of_any_age() {
    let case = one_session_case(true);
    let rig = rig_of(&case);
    age(&rig, LIFESPAN_MIN + 1, &case, true);
    playtime::clear_stranded_lock(&rig.ctx);
    assert!(!cache(&rig.ctx, GogCache::PlaytimeSyncQueue)
        .unwrap()
        .has("lock"));
}

/// Delta `gog-playtime-queue-never-expires`: a session queued more than the lifespan ago is still drained, and one appended to
/// an old queue keeps the sessions already in it.
#[tokio::test(start_paused = true)]
async fn a_queue_older_than_the_lifespan_still_drains() {
    let case = one_session_case(false);
    let rig = rig_of(&case);
    age(&rig, LIFESPAN_MIN + 1, &case, false);
    assert_eq!(
        playtime::drain(&rig.ctx, &rig.host).await,
        playtime::DrainEnd::Finished
    );
    rig.replay.finish().unwrap();
    assert_eq!(rig.queue_state().unwrap()["queue"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn a_session_appended_to_an_old_queue_keeps_the_sessions_in_it() {
    let case = one_session_case(false);
    let rig = rig_of(&case);
    rig.ctx.launch.engine.set_online(false);
    age(&rig, LIFESPAN_MIN + 1, &case, false);
    playtime::update_gog_playtime(
        &rig.ctx,
        &rig.host,
        APP,
        "2026-12-11T11:50:00.000Z",
        "2026-12-11T11:52:30.000Z",
    )
    .await
    .unwrap();
    let queue = cache(&rig.ctx, GogCache::PlaytimeSyncQueue).unwrap();
    let items = queue
        .entries()
        .into_iter()
        .find_map(|(key, value)| (key == GALAXY).then_some(value.to_value()))
        .unwrap();
    assert_eq!(items.as_array().map(Vec::len), Some(2), "{items}");
    assert_eq!(items[0]["appName"], APP);
}
