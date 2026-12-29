//! The Rust replay of `golden/auth` (92.2-04 recorded it from the real `NileUser`, D-13, D-18), through
//! `gamelib_nile::auth`: the account reader (`getUserData`), the login data (`getLoginData`, single flight), `register`
//! (`login`) and the sign-out (`logout`), on three platforms, in one family count at the MANIFEST floor.
//!
//! **What a case compares.** Per case, against the recording: the answer (`result`), the runner calls (argv, runner, env,
//! log sanitizer, abort id, log message prefix, observe, skip-error-handler and spawn class), the log lines in order
//! (level, prefix, text), the login-window calls (`state.seamCalls`), the `nileSignInChanged` frames against the TS notes
//! (`probeOutcomes.nile == healthy` is a `signedIn`, a sign-out is a `signedOut`), the sign-in epoch, the account the TS
//! stored (`state.userData`) against the account Rust answered, and, for a sign-out, that the wiki game info cache
//! (`rust: info_wiki_cache_clear`) is empty.
//!
//! **Deltas.** Rust differs from the TS in a few named places (`deltas.json`, each with its reason). A recorded case a
//! delta changes is compared against what Rust does instead, spelled out in [`rust_expects`]; a behaviour no recording
//! holds has its own golden under `golden/auth/deltas/` (same shape, with the expectation written in the file), and the
//! two flows no golden reaches are pinned by `login_stub.rs`. The log targets are the shell's to hand (as `nile_version`),
//! so they are not compared. The nile stores are compared where Rust owns them (92.2-17): the expiry flag a sign-in clears
//! and a sign-out clears, and after a sign-out the account copy gone, the install-info cache empty and the stored list
//! holding only the installed games. A sign-in leaves `nileConfigStore.userData` holding exactly the two fields Rust answered
//! (92.3-02, delta `nile-user-data-stores-name-and-user-id-only`), and no copy when it answered none; an account read writes
//! none (92.3 IN-07).
//! `probeOutcomes` stays the sign-in owner's and is not compared.
//!
//! A comparison is proved able to fail: a case with one field edited fails naming the case and the field.

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::login_window::{
    CookieRead, LoginCookie, LoginFuture, LoginWindow, LoginWindowError, NavEvent,
    StorageClearReport,
};
use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::sinks::EngineUi;
use gamelib_info::cache_view::{CacheView, WIKIGAMEINFO};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_log::format::is_js_space;
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_nile::auth::{login, login_data, logout, probe_session, user, RegisterArgs};
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};
use gamelib_nile::library::stores::{self, NileCache};
use gamelib_nile::parse::classify::{classify_nile_output, ClassifierInput};
use gamelib_nile::runner::{NileRunner, SeamFuture};
use gamelib_nile::testing::{
    assert_floor, golden_cases, golden_dir, host_form_value, load_transcript_named, manifest_of,
    Chunk, HOST_WINDOWS,
};
use gamelib_signin::SignInProbeOutcome;
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

/// The cases of `golden/auth`; the committed `MANIFEST.json` must equal it.
const AUTH_REPLAY_FLOOR: usize = 51;

/// The deltas this replay names; `deltas.json` holds exactly these keys.
const DELTAS: &[&str] = &[
    "nile-login-data-recovers-a-stale-session",
    "nile-logout-cleanup-runs-after-a-run-that-could-not-start",
    "nile-logout-cookie-failure-answers-error",
    "nile-logout-error-fixed-words",
    "nile-logout-removes-a-leftover-account-file",
    "nile-probe-undecryptable-token-is-expired",
    "nile-probe-missing-token-is-expired",
    "nile-register-error-line-fails-the-sign-in",
    "nile-register-refusal-log-redacts-register-values",
    "nile-probe-answers-only",
    "nile-sign-in-outcome-notes-are-the-shells",
    "nile-user-data-answers-name-and-user-id-only",
    "nile-user-data-corrupt-file-is-signed-out",
    "nile-user-data-stores-name-and-user-id-only",
    "nile-login-data-errors-are-fixed-words",
];

/// The path tokens the goldens write where a real root stood in the recording.
const PATH_PLACEHOLDERS: &[&str] = &["<HOME>", "<CONFIG>", "<BIN>", "<ARCH>"];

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

/// A login window that answers what a case says and records each call as the goldens spell it.
struct Window {
    /// Every cookie of the jar, whatever its domain.
    jar: u64,
    /// The cookies the domain filter keeps: the store's own.
    matched: u64,
    verified_deleted: u64,
    clear_rejects: bool,
    calls: Mutex<Vec<Value>>,
}

impl LoginWindow for Window {
    fn open(&self, _url: String, _visible: bool, _user_agent: String) -> LoginFuture<String> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn cookies(
        &self,
        _label: String,
        _host: String,
        _names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn cookies_for_domain(
        &self,
        label: String,
        domain: String,
        _names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        self.calls
            .lock()
            .unwrap()
            .push(json!({ "op": "cookiesForDomain", "label": label, "domain": domain }));
        let (total, matched) = (self.jar, self.matched);
        Box::pin(async move {
            let matched = (0..matched)
                .map(|i| LoginCookie {
                    name: format!("c{i}"),
                    domain: Some(domain.clone()),
                    value: String::new(),
                })
                .collect();
            Ok(CookieRead { total, matched })
        })
    }

    fn take_events(&self, _label: String) -> LoginFuture<Vec<NavEvent>> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn close(&self, _label: String) -> LoginFuture<bool> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn clear_cookies(&self, label: String, domain: String) -> LoginFuture<u64> {
        self.calls
            .lock()
            .unwrap()
            .push(json!({ "op": "clearCookies", "label": label, "domain": domain }));
        let (rejects, deleted) = (self.clear_rejects, self.verified_deleted);
        Box::pin(async move {
            if rejects {
                Err(LoginWindowError("failed"))
            } else {
                Ok(deleted)
            }
        })
    }

    fn clear_storage(
        &self,
        _origin: String,
        _user_agent: String,
    ) -> LoginFuture<StorageClearReport> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }
}

/// One scripted reply: what the child prints and how the run ends.
enum Reply {
    /// The `ExecResult` the recording holds, handed back as it is. The run prints nothing.
    Result(ExecResult),
    /// A run that prints `chunks` (to an observer) and exits with `code`.
    Transcript {
        chunks: Vec<Chunk>,
        code: Option<i64>,
    },
}

/// A [`NileRunner`] that records every call it is handed and answers the scripted reply for that call, the way
/// `callRunner` builds a result.
struct ReplayRunner {
    replies: Mutex<VecDeque<Reply>>,
    calls: Mutex<Vec<RunnerCallArgs>>,
}

impl ReplayRunner {
    fn new(replies: Vec<Reply>) -> Arc<ReplayRunner> {
        Arc::new(ReplayRunner {
            replies: Mutex::new(replies.into()),
            calls: Mutex::new(Vec::new()),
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
            let (chunks, code) = match reply {
                Reply::Result(result) => return result,
                Reply::Transcript { chunks, code } => (chunks, code),
            };
            let (mut stdout, mut stderr) = (String::new(), String::new());
            for chunk in &chunks {
                if observe {
                    sink.chunk(chunk.pipe, &chunk.text);
                }
                match chunk.pipe {
                    Pipe::Stdout => stdout.push_str(&chunk.text),
                    Pipe::Stderr => stderr.push_str(&chunk.text),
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
        Arc::new(ReqwestHttp::new()),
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

fn replies_of(name: &str, case: &Value) -> Result<Vec<Reply>, String> {
    case["reply"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(at, reply)| {
            if reply["result"].is_object() {
                Ok(Reply::Result(exec_of(&reply["result"])))
            } else {
                Err(format!("{name}: reply {at} holds no result"))
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// One replay context
// ---------------------------------------------------------------------------------------------------------

struct Replay {
    _root: tempfile::TempDir,
    roots: Roots,
    runner: Arc<ReplayRunner>,
    recorder: Arc<Recorder>,
    frames: Arc<Frames>,
    window: Arc<Window>,
    ctx: NileCtx,
}

/// The account file nile 1.2.0 writes (flat), as the oracle's synthetic user.
const STANDARD_USER: &str = r#"{"user_id":"synthetic-user","name":"Synthetic User"}"#;

/// What a case puts in `current_user.json` before it runs, or `None` for no file.
fn seeded_user_file(name: &str, case: &Value) -> Option<String> {
    let input = &case["input"];
    // A seeded account file reads like any other: whether its token still decrypts is nile's business.
    if case["seed"]["currentUser"].is_string() {
        return Some(STANDARD_USER.to_string());
    }
    match case["entry"].as_str().unwrap_or("") {
        "NileUser.getUserData" => match input["file"].as_str() {
            Some("current_user.json") => Some(match input["shape"].as_str() {
                None => STANDARD_USER.to_string(),
                Some("empty file") => String::new(),
                Some("{}") => "{}".to_string(),
                Some("pre-1.2.0 nested") => {
                    r#"{"extensions":{"customer_info":{"user_id":"synthetic-user","name":"Synthetic User"}}}"#
                        .to_string()
                }
                Some(other) => panic!("{name}: a user file shape of {other}"),
            }),
            _ => None,
        },
        // `register` writes the file the sign-in then reads; the recording's `login-ok` has it, `login-no-user-file` not.
        "NileUser.login" if own_name(name, case).starts_with("login-ok") => {
            Some(STANDARD_USER.to_string())
        }
        _ => None,
    }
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
    write_bundled_nile(&public, platform);
    let paths = NilePaths::derive(&app, &home, &root.path().join("tools"));
    std::fs::create_dir_all(&paths.nile_config).map_err(|e| e.to_string())?;
    let roots = Roots {
        home: home.clone(),
        config: paths.config_dir.clone(),
        bin: public.join("bin"),
    };

    let input = &case["input"];
    let window = Arc::new(Window {
        jar: input["cookieJar"].as_u64().unwrap_or(0),
        // A recording's jar is the store's own cookies (the TS harness never modelled another domain's), so every one
        // matches unless a delta golden says otherwise.
        matched: input["cookieMatched"]
            .as_u64()
            .or_else(|| input["cookieJar"].as_u64())
            .unwrap_or(0),
        verified_deleted: input["verifiedDeleted"]
            .as_u64()
            .or_else(|| input["cookieJar"].as_u64())
            .unwrap_or(0),
        clear_rejects: input["cookieClear"] == "rejects",
        calls: Mutex::new(Vec::new()),
    });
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
    let mut ctx = NileCtx::new(launch, paths, platform).with_runner(runner.clone());
    if input["seamInstalled"] != false {
        ctx = ctx.with_login_window(window.clone());
    }

    if let Some(text) = seeded_user_file(name, case) {
        let file = if input["file"] == "user.json (pre-1.2.0 name only)" {
            "user.json"
        } else {
            "current_user.json"
        };
        std::fs::write(ctx.paths.nile_config.join(file), text).map_err(|e| e.to_string())?;
    } else if input["file"] == "user.json (pre-1.2.0 name only)" {
        std::fs::write(ctx.paths.nile_config.join("user.json"), STANDARD_USER)
            .map_err(|e| e.to_string())?;
    }
    // A sign-out clears the wiki cache the info crate owns; one entry shows it emptied.
    if case["entry"] == "NileUser.logout" {
        let info = &ctx.launch.info;
        CacheView::open(
            &info.host,
            &info.paths.user_data,
            WIKIGAMEINFO,
            info.clock.clone(),
        )
        .and_then(|view| view.set("seeded-title", Json::from(json!({ "seeded": true }))))
        .map_err(|e| format!("{name}: the wiki cache could not be seeded: {e}"))?;
    }
    seed_nile_stores(name, case, &ctx)?;
    Ok(Replay {
        _root: root,
        roots,
        runner,
        recorder,
        frames,
        window,
        ctx,
    })
}

/// The nile stores a sign-in or sign-out moves (92.2-17): a latched expiry flag where the recording had one (a sign-out
/// always has one to clear), and for a sign-out the TS owner's copy of the account, a cached install info, and a stored
/// list of one installed game and one that is not.
fn seed_nile_stores(name: &str, case: &Value, ctx: &NileCtx) -> Result<(), String> {
    let seeded = |what: &str| format!("{name}: the {what} could not be seeded");
    let logout = case["entry"] == "NileUser.logout";
    if case["input"]["expiredLatched"] == true || logout {
        stores::config_store(ctx)
            .and_then(|store| {
                store
                    .set(stores::EXPIRED_KEY, Json::Bool(true))
                    .map_err(|_| stores::StoreUnavailable)
            })
            .map_err(|_| seeded("expiry latch"))?;
    }
    if logout {
        stores::config_store(ctx)
            .and_then(|store| {
                store
                    .set(stores::USER_DATA_KEY, Json::from(json!({ "user_id": "u" })))
                    .map_err(|_| stores::StoreUnavailable)
            })
            .map_err(|_| seeded("account copy"))?;
        stores::cache(ctx, NileCache::InstallInfo)
            .and_then(|view| {
                view.set("installed-app", Json::from(json!({ "game": {} })))
                    .map_err(|_| stores::StoreUnavailable)
            })
            .map_err(|_| seeded("install info"))?;
        let list = [("installed-app", true), ("other-app", false)]
            .map(|(app, installed)| json!({ "app_name": app, "is_installed": installed }));
        stores::write_library(ctx, list.iter().cloned().map(Json::from).collect())
            .map_err(|_| seeded("library list"))?;
    }
    Ok(())
}

/// The account copy a sign-in leaves in `nileConfigStore`: exactly `{ name, user_id }` of the account Rust answered, and no
/// `userData` key when it answered none (a read, which writes nothing, passes `None`).
fn check_user_data_copy(name: &str, answered: Option<&Value>, ctx: &NileCtx) -> Result<(), String> {
    let stored = stores::config_store(ctx)
        .map_err(|_| format!("{name}: the config store did not open"))?
        .get(stores::USER_DATA_KEY)
        .map(|copy| copy.to_value());
    let want =
        answered.map(|account| json!({ "name": account["name"], "user_id": account["user_id"] }));
    same_case(
        name,
        "nileConfigStore.userData",
        stored.unwrap_or(Value::Null),
        want.unwrap_or(Value::Null),
    )
}

/// What a sign-in or sign-out leaves in the nile stores: the flag, and for a sign-out the account copy and the caches.
fn check_nile_stores(name: &str, case: &Value, ctx: &NileCtx) -> Result<(), String> {
    same_case(
        name,
        "state.expired",
        if stores::expired(ctx) {
            json!(true)
        } else {
            Value::Null
        },
        case["state"]["expired"].clone(),
    )?;
    if case["entry"] != "NileUser.logout" {
        return Ok(());
    }
    let account = stores::config_store(ctx)
        .map_err(|_| format!("{name}: the config store did not open"))?
        .get(stores::USER_DATA_KEY);
    same_case(
        name,
        "nileConfigStore.userData",
        json!(account.is_some()),
        json!(false),
    )?;
    let install = stores::cache(ctx, NileCache::InstallInfo)
        .map_err(|_| format!("{name}: the install cache did not open"))?;
    same_case(
        name,
        "nile_install_info",
        json!(install.entries().len()),
        json!(0),
    )?;
    let kept: Vec<Value> = stores::stored_library(ctx)
        .iter()
        .map(Json::to_value)
        .collect();
    same_case(
        name,
        "nile_library",
        Value::Array(kept),
        json!([{ "app_name": "installed-app", "is_installed": true }]),
    )
}

// ---------------------------------------------------------------------------------------------------------
// Comparison
// ---------------------------------------------------------------------------------------------------------

/// Both sides go through `host_form_value` first (D-13): the recordings are darwin and linux runs, replayed on every
/// host, and on a Windows host the crate joins with `\` where the recording has `/`.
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
    let sanitizer = match args.log_sanitizer {
        Some(LogSanitizer::NileAuth) => json!("nileAuth"),
        None => Value::Null,
        Some(_) => json!("another sanitizer"),
    };
    same(
        name,
        at,
        "logSanitizer",
        sanitizer,
        recorded.get("logSanitizer").cloned().unwrap_or(Value::Null),
    )?;
    same(
        name,
        at,
        "abortId",
        json!(args.abort_id),
        recorded.get("abortId").cloned().unwrap_or(Value::Null),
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
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), norm_threw(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(norm_threw).collect()),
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
    frames: Vec<Value>,
    epoch: u64,
    seam_calls: Vec<Value>,
    /// The account file after: `Some(true)` present, `Some(false)` removed, `None` not asked.
    user_file_after: Option<bool>,
}

/// The `nileSignInChanged` frame of a kind.
fn frame(kind: &str) -> Value {
    json!(["nileSignInChanged", { "kind": kind }])
}

/// The expectation of a recorded TS case, with the deltas applied (each named in `deltas.json`).
fn rust_expects(name: &str, case: &Value) -> Result<Expect, String> {
    if case["delta"].is_string() {
        let list = |key: &str| case[key].as_array().cloned().unwrap_or_default();
        return Ok(Expect {
            result: case["result"].clone(),
            log: list("log")
                .iter()
                .map(|l| l.as_str().unwrap_or_default().to_string())
                .collect(),
            frames: list("frames"),
            epoch: case["epoch"].as_u64().unwrap_or(0),
            seam_calls: list("seamCalls"),
            user_file_after: case["state"]["userFile"].as_str().map(|s| s == "kept"),
        });
    }
    let entry = case["entry"].as_str().unwrap_or("");
    let base = base_name(own_name(name, case));
    let mut result = norm_threw(&case["result"]);
    let mut log: Vec<String> = case["log"]
        .as_array()
        .ok_or_else(|| format!("{name}: no log"))?
        .iter()
        .map(|l| l.as_str().unwrap_or_default().to_string())
        // delta nile-user-data-stores-name-and-user-id-only
        .filter(|line| line != "INFO Nile: Saved user data to config file")
        .collect();
    let mac = case["platform"] == "darwin";
    let seam_calls = case["state"]["seamCalls"]
        .as_array()
        .cloned()
        .unwrap_or_default();

    match base {
        // delta nile-user-data-corrupt-file-is-signed-out
        "user-data-corrupt" => {
            result = json!({ "returned": null });
            log = vec!["ERROR Nile: current_user.json is not a JSON object".to_string()];
        }
        // delta nile-user-data-answers-name-and-user-id-only
        "user-data-nested-legacy" => {
            result = json!({ "returned": null });
            log = vec!["ERROR Nile: current_user.json holds no user_id".to_string()];
        }
        // delta nile-login-data-errors-are-fixed-words: a thrown answer is still a thrown answer.
        // delta nile-logout-cookie-failure-answers-error
        "logout-cookie-clear-rejects" | "logout-zero-deleted" if mac => {
            result = json!({ "returned": { "error": "nile_logout:cookies-remain" } });
        }
        _ => {}
    }
    match base {
        // delta nile-logout-error-fixed-words
        "logout-cookie-clear-rejects" if mac => {
            log = vec!["WARNING Nile: Amazon logout: cookie clear failed: failed".to_string()];
        }
        "logout-no-seam" if mac => {
            log = vec!["WARNING Nile: Amazon logout: cookie clear failed: no-window".to_string()];
        }
        _ => {}
    }

    let probe_healthy = case["state"]["probeOutcomes"]["nile"] == "healthy";
    let signed_in = entry == "NileUser.login" && probe_healthy;
    let signed_out = entry == "NileUser.logout";
    Ok(Expect {
        result,
        log,
        frames: if signed_in {
            vec![frame("signedIn")]
        } else if signed_out {
            vec![frame("signedOut")]
        } else {
            Vec::new()
        },
        epoch: u64::from(signed_in || signed_out),
        seam_calls,
        user_file_after: None,
    })
}

/// How an entry's answer is spelled: a single call's `{returned: v}` or `{threw}`, a pair's plain array.
async fn run_entry(
    name: &str,
    case: &Value,
    replay: &Replay,
) -> Result<(Value, Option<Value>), String> {
    let ctx = &replay.ctx;
    let host = RunnerHost::default();
    let data_of = |outcome: Result<gamelib_nile::parse::json::LoginData, _>| match outcome {
        Ok(data) => json!({ "returned": serde_json::to_value(data).unwrap() }),
        Err(_) => json!({ "threw": true }),
    };
    let answer = match case["entry"].as_str().unwrap_or("") {
        "NileUser.getLoginData" => (data_of(login_data(ctx, &host).await), None),
        "NileUser.getLoginData x2" => {
            let (a, b) = tokio::join!(login_data(ctx, &host), login_data(ctx, &host));
            let (a, b) = (data_of(a), data_of(b));
            (json!({ "returned": [a["returned"], b["returned"]] }), None)
        }
        "NileUser.getLoginData then getLoginData" => {
            let first = data_of(login_data(ctx, &host).await);
            let second = data_of(login_data(ctx, &host).await);
            (json!({ "returned": [first, second] }), None)
        }
        "NileUser.login" => {
            let input = &case["input"];
            let args: RegisterArgs = serde_json::from_value(json!({
                "code": input["code"],
                "code_verifier": input["code_verifier"],
                "serial": input["serial"],
                "client_id": input["client_id"],
            }))
            .map_err(|e| format!("{name}: the register data: {e}"))?;
            let outcome = login(ctx, &host, &args).await;
            let user = outcome
                .user
                .as_ref()
                .map(|u| serde_json::to_value(u).unwrap());
            (
                json!({ "returned": serde_json::to_value(&outcome).unwrap() }),
                user,
            )
        }
        "NileUser.logout" => {
            let answer = match logout(ctx, &host).await {
                Ok(()) => Value::Null,
                Err(error) => json!({ "error": error.text() }),
            };
            (json!({ "returned": answer }), None)
        }
        "NileUser.getUserData" => {
            let user = user::user_data(ctx).map(|u| serde_json::to_value(u).unwrap());
            (
                json!({ "returned": user.clone().unwrap_or(Value::Null) }),
                user,
            )
        }
        other => return Err(format!("{name}: no entry for `{other}`")),
    };
    Ok(answer)
}

/// Replays one case. `Ok` is a compared case.
async fn replay_case(name: &str, case: &Value) -> Result<(), String> {
    let replay = replay_ctx(name, case)?;
    let expect = rust_expects(name, case)?;
    let (answer, user) = run_entry(name, case, &replay).await?;

    same_case(name, "result", norm_threw(&answer), expect.result.clone())?;

    // The runner calls.
    let recorded_calls = case["runnerCalls"].as_array().cloned().unwrap_or_default();
    let seen = replay.runner.calls();
    if seen.len() != recorded_calls.len() {
        return Err(format!(
            "{name}: the crate ran {} calls, the recording has {}",
            seen.len(),
            recorded_calls.len()
        ));
    }
    for (at, (args, recorded)) in seen.iter().zip(&recorded_calls).enumerate() {
        check_call(name, at, args, recorded, &replay.roots)?;
    }

    let log = replay.recorder.lines.lock().unwrap().clone();
    same_case(name, "log", json!(log), json!(expect.log))?;
    same_case(
        name,
        "frames",
        Value::Array(replay.frames.sent.lock().unwrap().clone()),
        Value::Array(expect.frames.clone()),
    )?;
    same_case(
        name,
        "epoch",
        json!(gamelib_nile::auth::epoch(&replay.ctx)),
        json!(expect.epoch),
    )?;
    same_case(
        name,
        "seamCalls",
        Value::Array(replay.window.calls.lock().unwrap().clone()),
        Value::Array(expect.seam_calls.clone()),
    )?;

    if let Some(kept) = expect.user_file_after {
        let present = replay.ctx.paths.user_json.exists();
        same_case(name, "currentUserFile", json!(present), json!(kept))?;
    }

    let answered_user = user.clone();
    // The account the TS stored is the account Rust answered (a case with no stored account answers none).
    if !case["delta"].is_string() && base_name(name) != "user-data-nested-legacy" {
        let stored = case["state"]["userData"].clone();
        let answered = user.unwrap_or(Value::Null);
        // The TS answered and stored the same object; Rust answers the two fields it reads.
        same_case(name, "state.userData", answered, stored)?;
    }

    check_nile_stores(name, case, &replay.ctx)?;
    // Only a sign-in stores the copy (92.3 IN-07): an account read writes nothing, so after any other entry there is none.
    if case["entry"] == "NileUser.login" {
        check_user_data_copy(name, answered_user.as_ref(), &replay.ctx)?;
    } else if case["entry"] != "NileUser.logout" {
        check_user_data_copy(name, None, &replay.ctx)?;
    }

    // A sign-out empties the wiki cache the info crate owns.
    if case["entry"] == "NileUser.logout" {
        let info = &replay.ctx.launch.info;
        let view = CacheView::open(
            &info.host,
            &info.paths.user_data,
            WIKIGAMEINFO,
            info.clock.clone(),
        )
        .map_err(|e| format!("{name}: {e}"))?;
        same_case(
            name,
            "rust.info_wiki_cache_clear",
            json!(view.entries().len()),
            json!(0),
        )?;
    }
    Ok(())
}

async fn replay_cases(cases: &[(String, Value)]) -> Result<usize, String> {
    for (name, case) in cases {
        replay_case(name, case).await?;
    }
    Ok(cases.len())
}

// ---------------------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------------------

#[test]
fn the_manifest_counts_the_cases_on_disk() {
    let dir = golden_dir("auth");
    let (count, floor) = manifest_of(&dir);
    assert_eq!(count, golden_cases("auth").len());
    assert_eq!(floor, AUTH_REPLAY_FLOOR);
    assert_eq!(count, AUTH_REPLAY_FLOOR);
}

#[tokio::test]
async fn golden_auth_replays_every_case_in_one_family_at_the_manifest_floor() {
    let cases = golden_cases("auth");
    let compared = replay_cases(&cases).await.unwrap_or_else(|e| panic!("{e}"));
    assert_floor("golden/auth replay", compared, AUTH_REPLAY_FLOOR);
}

/// The goldens of the behaviours no TS recording holds: `golden/auth/deltas/*.json`.
fn delta_cases() -> Vec<(String, Value)> {
    let dir = golden_dir("auth").join("deltas");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|file| {
            let text = std::fs::read_to_string(dir.join(&file)).unwrap();
            let case: Value =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{file} is not JSON: {e}"));
            (file.trim_end_matches(".json").to_string(), case)
        })
        .collect()
}

#[tokio::test]
async fn every_delta_golden_replays() {
    let cases: Vec<(String, Value)> = delta_cases()
        .into_iter()
        .filter(|(_, case)| case["entry"] != "probeNileSession")
        .collect();
    assert!(cases.len() >= 2, "the delta goldens went missing");
    replay_cases(&cases).await.unwrap_or_else(|e| panic!("{e}"));
}

/// The probe delta: the real `auth-expired` transcript through `probe_session`.
#[tokio::test]
async fn the_probe_answers_expired_for_the_undecryptable_token_the_ts_called_unknown() {
    let (name, case) = delta_cases()
        .into_iter()
        .find(|(_, case)| case["entry"] == "probeNileSession")
        .expect("the probe delta golden is missing");
    let transcript = load_transcript_named(case["transcript"].as_str().unwrap());
    let output = format!(
        "{}{}",
        transcript.pipe_text(Pipe::Stdout),
        transcript.pipe_text(Pipe::Stderr)
    );
    // What the TS (and the unchanged classifier) said of the same bytes, from the recording.
    assert_eq!(case["recorded"]["result"], "unknown");
    let ts_verdict = classify_nile_output(ClassifierInput {
        output: &output,
        observed: true,
        errored: transcript.errored(),
        aborted: false,
    });
    assert_eq!(ts_verdict, SignInProbeOutcome::Unknown);

    let runner = ReplayRunner::new(vec![Reply::Transcript {
        chunks: transcript.chunks.clone(),
        code: transcript.meta["exit"]["code"].as_i64(),
    }]);
    let root = tempfile::tempdir().unwrap();
    let (home, app, public) = (
        root.path().join("home"),
        root.path().join("app"),
        root.path().join("public"),
    );
    for dir in [&home, &app, &public] {
        std::fs::create_dir_all(dir).unwrap();
    }
    write_bundled_nile(&public, Platform::Mac);
    let frames = Arc::new(Frames::default());
    let recorder = Arc::new(Recorder::default());
    let launch = launch_ctx(
        &app,
        &home,
        Platform::Mac,
        public.clone(),
        recorder.clone(),
        frames.clone(),
    );
    let paths = NilePaths::derive(&app, &home, &root.path().join("tools"));
    let roots = Roots {
        home,
        config: paths.config_dir.clone(),
        bin: public.join("bin"),
    };
    let ctx = NileCtx::new(launch, paths, Platform::Mac).with_runner(runner.clone());

    let answer = probe_session(&ctx, &RunnerHost::default()).await;
    assert_eq!(
        json!(gamelib_nile::auth::frame::outcome_word(answer.outcome)),
        case["result"]
    );
    assert_eq!(json!(answer.epoch), case["epoch"]);
    let calls = runner.calls();
    assert_eq!(calls.len(), 1);
    check_call(&name, 0, &calls[0], &case["runnerCall"], &roots).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        Value::Array(frames.sent.lock().unwrap().clone()),
        Value::Array(case["frames"].as_array().unwrap().clone())
    );
    // The probe logs nothing: the output of a failed run can carry tokens.
    assert!(recorder.lines.lock().unwrap().is_empty());
}

#[test]
fn deltas_json_names_the_replay_differences() {
    let bytes = std::fs::read(golden_dir("auth").join("deltas.json")).expect("deltas.json");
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

#[test]
fn every_delta_golden_names_a_delta_deltas_json_holds() {
    for (name, case) in delta_cases() {
        let delta = case["delta"].as_str().unwrap_or_default();
        assert!(
            DELTAS.contains(&delta),
            "{name}: delta `{delta}` is unnamed"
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
    let cases = golden_cases("auth");
    let find = |name: &str| {
        cases
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no case {name}"))
            .1
            .clone()
    };
    let ok = find("login-ok--linux");
    let data = find("login-data--linux");
    let out = find("logout--darwin");
    let user_case = find("user-data--linux");
    let name = "case--x";

    let mutations: Vec<(&str, Value, &str)> = vec![
        (
            "abortId",
            edited(&data, |c| {
                c["runnerCalls"][0]["abortId"] = json!("nile-other")
            }),
            "abortId",
        ),
        (
            "commandParts",
            edited(&ok, |c| {
                c["runnerCalls"][0]["commandParts"][1] = json!("--other")
            }),
            "commandParts",
        ),
        (
            "result",
            edited(&ok, |c| c["result"]["returned"]["status"] = json!("failed")),
            "result",
        ),
        (
            "log",
            edited(&ok, |c| c["log"][0] = json!("INFO Nile: not what it logs")),
            "log",
        ),
        (
            "sanitizer",
            edited(&data, |c| {
                c["runnerCalls"][0]["logSanitizer"] = json!("gogAuth")
            }),
            "logSanitizer",
        ),
        (
            "seam call",
            edited(&out, |c| {
                c["state"]["seamCalls"][0]["domain"] = json!("example.test")
            }),
            "seamCalls",
        ),
        (
            "account",
            edited(&user_case, |c| {
                c["state"]["userData"]["user_id"] = json!("someone-else")
            }),
            "state.userData",
        ),
        (
            "platform",
            edited(&data, |c| c["platform"] = json!("darwin")),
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
    let cases = golden_cases("auth");
    for wanted in [
        "login-ok--linux",
        "login-data--linux",
        "logout--darwin",
        "user-data--linux",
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
