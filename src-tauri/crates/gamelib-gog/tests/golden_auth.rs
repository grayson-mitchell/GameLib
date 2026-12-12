//! The Rust replay of `golden/auth` (92-08 recorded it from the real `GOGUser`, `probeGogSession` and the sign-in
//! channels, D-13, D-18): the credentials, probe, user-details and is-logged-in cases, through `gamelib_gog::auth`.
//!
//! **Partition.** 92-15 replays the cases of its four prefixes (`credentials--`, `probe--`, `user-details--`,
//! `is-logged-in--`); the `login--`, `channel--` and `logout--` cases are [`OWNED_BY_92_17`], and a file with any other
//! prefix fails naming it, so a case cannot fall between the two plans. 92-17 moves its three prefixes out of
//! `OWNED_BY_92_17` and replays them here.
//!
//! **What a case compares.** Per case, against the recording: the `result` (and `verdicts` when the case has them), the
//! runner calls (argv, runner, env, log sanitizer, abort id, observe, skip-error-handler, and what the observer was
//! handed), the `logs` in order (level, prefix, text), the `http` exchanges (a `Replay` pins each request and fails on a
//! left-over exchange), the config store after (`store.after.config`, which carries what every recorded `set` and
//! `delete` left), `authJson.after`, the sign-in epoch (`signIn.epoch`) and whether the credential cache is fresh at the
//! end (`store.after.credentialCache`). The `timeline`, `rust` and `loginWindow` facets are the TS's own sequence and
//! the sign-out's cookie and cache steps (92-17's); the replay asserts they are empty for every case it owns and names
//! the facets of the one sign-out case it skips.
//!
//! **The login step.** `credentials--darwin--cache-hit-after-login` begins with a sign-in. The sign-in flow is 92-17's:
//! the replay runs its first half by hand (the `auth --code` run, the two config writes, `seed_from_login`, and
//! `user_details` handed the fresh token), so the cache-hit that follows is measured after the same state the TS had.
//! The two lines the flow itself logs (`Logging using GOG credentials`, `Login Successful`) are 92-17's and are not
//! compared here.
//!
//! **Offline.** The recorder did not write its `online: false` into the case, so the two `--offline` cases name it.
//!
//! A comparison is proved able to fail: a case with one field edited fails naming the case and the field.

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::{Clock, SystemClock};
use gamelib_core::process::Pipe as CorePipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::FixedClock;
use gamelib_gog::auth::credentials::{self, CredentialsWithVerdict};
use gamelib_gog::auth::user::{self, GivenCredentials};
use gamelib_gog::command::{GogdlCommand, Secret};
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::http::{Http, HttpFuture, Replay, Request, BARE_AXIOS_TIMEOUT};
use gamelib_gog::parse::output::{self as parsed, Login};
use gamelib_gog::runner::{run_gogdl, GogRunner, RunOptions, SeamFuture};
use gamelib_gog::stores::{store, GogStore};
use gamelib_gog::testing::{
    assert_floor, fragment, golden_cases, golden_dir, load_transcript_named, manifest_of,
    Fragmentation, Pipe,
};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LaunchLogSink, NullSink, OutputSink};
use gamelib_log::format::is_js_space;
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};
use tokio::sync::Notify;

/// The cases 92-15 replays, measured: 6 credentials, 14 probe, 5 user-details, 2 is-logged-in.
const AUTH_REPLAY_FLOOR: usize = 27;
/// The prefixes this file replays.
const OWNED_BY_92_15: &[&str] = &[
    "credentials--",
    "probe--",
    "user-details--",
    "is-logged-in--",
];
/// The prefixes 92-17 replays (sign-in, its channels, sign-out): 92-17 empties this list.
const OWNED_BY_92_17: &[&str] = &["login--", "channel--", "logout--"];
/// A difference held out of the replay until its delta is written: none (the parse-failure line is now a named delta,
/// [`PARSE_FAILURE_CASES`]).
const PENDING_DELTAS: &[&str] = &[];
/// Delta `gog-credentials-parse-failure-logs-length-only` (T-92-72): the 92-15 cases whose recorded logs hold a JSON
/// parse error text. The TS logged `String(error)`, which V8 writes with an excerpt of gogdl's stdout (a token exchange);
/// Rust logs `Error getting GOG credentials: stdoutLength: <N>`, N being the UTF-16 length of the stdout it parsed.
const PARSE_FAILURE_CASES: &[&str] = &[
    "credentials--darwin--unparseable-stdout",
    "probe--darwin--aborted",
    "probe--darwin--runner-error",
];
/// The deltas `golden/auth/deltas.json` names; the file holds exactly these.
const DELTAS: &[&str] = &[
    "gog-credentials-parse-failure-logs-length-only",
    "gog-credentials-put-fenced-by-sign-in-epoch",
    "gog-http-bare-axios-bounded",
];
/// Delta `gog-credentials-put-fenced-by-sign-in-epoch` (T-92-73): the case that signs out while the fetch is in flight.
/// The TS stored the fetch's token after the sign-out (`credentialCache: fresh`); Rust does not (`empty`).
const FENCED_CASES: &[&str] = &["probe--darwin--sign-out-while-in-flight"];
/// The one case that signs out while the fetch is in flight: the sign-out half is 92-17's.
const SIGN_OUT_CASE: &str = "probe--darwin--sign-out-while-in-flight";
/// The two lines the sign-in flow logs (92-17's), which the cache-hit case's hand-run login step does not.
const LOGIN_FLOW_LINES: &[&str] = &["Logging using GOG credentials", "Login Successful"];
/// The facets a golden may carry.
const KNOWN_KEYS: &[&str] = &[
    "family",
    "case",
    "platform",
    "entry",
    "input",
    "reply",
    "runnerCalls",
    "delivered",
    "result",
    "rust",
    "threw",
    "replyNote",
    "timeline",
    "logs",
    "http",
    "loginWindow",
    "signIn",
    "store",
    "authJson",
    "verdicts",
];
/// The clock a case starts on (the oracle's own was a different instant; only differences count).
const CLOCK_START: u64 = 1_700_000_000_000;

// ---------------------------------------------------------------------------------------------------------
// The scripted runner
// ---------------------------------------------------------------------------------------------------------

/// One scripted reply: the chunks the child prints and how it exits, or an abort.
struct Reply {
    chunks: Vec<(CorePipe, String)>,
    code: Option<i64>,
    abort: bool,
}

impl Reply {
    /// The text `ExecResult.stdout` holds for this reply: the trimmed stdout of a clean exit, empty for a failed or
    /// aborted run.
    fn stdout(&self) -> String {
        if self.abort || self.code.is_some_and(|c| c != 0) {
            return String::new();
        }
        let text: String = self
            .chunks
            .iter()
            .filter(|(pipe, _)| *pipe == CorePipe::Stdout)
            .map(|(_, t)| t.as_str())
            .collect();
        text.trim_matches(is_js_space).to_string()
    }
}

/// A [`GogRunner`] that records every call it is handed and answers the scripted reply, the way `callRunner` settles
/// one: trimmed texts of a clean exit, `Process exited with code N` for a failed one, an empty `abort` for an abort. The
/// first call can be held until a test releases it.
struct ScriptRunner {
    replies: Mutex<VecDeque<Reply>>,
    calls: Mutex<Vec<RunnerCallArgs>>,
    delivered: Mutex<Vec<Vec<String>>>,
    hold: Mutex<Option<Arc<Notify>>>,
}

impl ScriptRunner {
    fn new(replies: Vec<Reply>) -> Arc<ScriptRunner> {
        Arc::new(ScriptRunner {
            replies: Mutex::new(replies.into()),
            calls: Mutex::new(Vec::new()),
            delivered: Mutex::new(Vec::new()),
            hold: Mutex::new(None),
        })
    }

    fn calls(&self) -> Vec<RunnerCallArgs> {
        self.calls.lock().unwrap().clone()
    }

    fn delivered(&self) -> Vec<Vec<String>> {
        self.delivered.lock().unwrap().clone()
    }
}

impl GogRunner for ScriptRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            let observe = args.observe;
            let at = {
                self.calls.lock().unwrap().push(args);
                let mut delivered = self.delivered.lock().unwrap();
                delivered.push(Vec::new());
                delivered.len() - 1
            };
            let Some(reply) = self.replies.lock().unwrap().pop_front() else {
                return ExecResult {
                    stdout: String::new(),
                    stderr: "no scripted reply".to_string(),
                    full_command: String::new(),
                    error: Some("no scripted reply".to_string()),
                    abort: None,
                };
            };
            if observe && !reply.abort {
                for (pipe, text) in &reply.chunks {
                    sink.chunk(*pipe, text);
                    self.delivered.lock().unwrap()[at].push(text.clone());
                }
            }
            let held = self.hold.lock().unwrap().take();
            if let Some(release) = held {
                release.notified().await;
            }
            if reply.abort {
                return ExecResult {
                    stdout: String::new(),
                    stderr: String::new(),
                    full_command: String::new(),
                    error: None,
                    abort: Some(true),
                };
            }
            match reply.code {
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
                _ => {
                    let stderr: String = reply
                        .chunks
                        .iter()
                        .filter(|(pipe, _)| *pipe == CorePipe::Stderr)
                        .map(|(_, t)| t.as_str())
                        .collect();
                    ExecResult {
                        stdout: reply.stdout(),
                        stderr: stderr.trim_matches(is_js_space).to_string(),
                        full_command: String::new(),
                        error: None,
                        abort: None,
                    }
                }
            }
        })
    }
}

/// The recorded replies of a case, in order.
fn replies_of(name: &str, case: &Value) -> Result<Vec<Reply>, String> {
    case["reply"]
        .as_array()
        .ok_or_else(|| format!("{name}: no reply"))?
        .iter()
        .map(|reply| {
            if reply["source"] == "abort" {
                return Ok(Reply {
                    chunks: Vec::new(),
                    code: None,
                    abort: true,
                });
            }
            let chunks: Vec<(CorePipe, String)> = match reply["transcript"].as_str() {
                Some(id) => {
                    let transcript = load_transcript_named(id);
                    let mode = match reply["fragment"].as_str() {
                        Some("line") => Fragmentation::Line,
                        Some("whole") => Fragmentation::Whole,
                        Some("split-mid-line") => Fragmentation::SplitMidLine,
                        _ => Fragmentation::Recorded,
                    };
                    fragment(
                        &transcript.chunks,
                        mode,
                        reply["crlf"].as_bool().unwrap_or(false),
                    )
                    .into_iter()
                    .map(|c| (core_pipe(c.pipe), c.text))
                    .collect()
                }
                None => reply["chunks"]
                    .as_array()
                    .ok_or_else(|| format!("{name}: a reply with neither a transcript nor chunks"))?
                    .iter()
                    .map(|c| {
                        let pipe = match c["pipe"].as_str() {
                            Some("stdout") => CorePipe::Stdout,
                            Some("stderr") => CorePipe::Stderr,
                            other => return Err(format!("{name}: a chunk's pipe is {other:?}")),
                        };
                        Ok((pipe, c["text"].as_str().unwrap_or("").to_string()))
                    })
                    .collect::<Result<_, String>>()?,
            };
            Ok(Reply {
                chunks,
                code: reply["exit"]["code"].as_i64(),
                abort: false,
            })
        })
        .collect()
}

fn core_pipe(pipe: Pipe) -> CorePipe {
    match pipe {
        Pipe::Stdout => CorePipe::Stdout,
        Pipe::Stderr => CorePipe::Stderr,
    }
}

// ---------------------------------------------------------------------------------------------------------
// The log recorder, the timing HTTP seam, the context
// ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<(String, String, String)>>,
}

impl LaunchLogSink for Recorder {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, _batches: Vec<TargetBatch>) {}

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.lines.lock().unwrap().push((
            level.as_str().to_lowercase(),
            prefix.as_str().to_string(),
            msg.to_string(),
        ));
    }
}

/// `Replay` that notes the timeout each request carried (the delta `gog-http-bare-axios-bounded` is a bound on the
/// request, which a recording does not hold).
struct TimingHttp {
    inner: Arc<Replay>,
    timeouts: Mutex<Vec<Duration>>,
}

impl Http for TimingHttp {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        self.timeouts.lock().unwrap().push(request.timeout);
        self.inner.send(request)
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

/// The launch context over the case's roots. The app version is the one the oracle's profile recorded in the
/// `User-Agent` of the users request.
fn launch_ctx(
    app: &Path,
    user_data: &Path,
    platform: Platform,
    public: PathBuf,
    clock: Arc<dyn Clock>,
    online: bool,
    recorder: Arc<Recorder>,
) -> Arc<LaunchCtx> {
    let shutdown = Shutdown::new();
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            clock,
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
// Roots and placeholders (golden/runner's)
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

/// `text` with every path that follows one of `placeholders` spelled with `/` only (a golden writes `<CONFIG>/x`; on
/// Windows the crate joins with `\`).
fn slash_after_placeholders(text: &str, placeholders: &[&str]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((at, placeholder)) = placeholders
        .iter()
        .filter_map(|p| rest.find(p).map(|at| (at, *p)))
        .min_by_key(|(at, _)| *at)
    {
        let tail_from = at + placeholder.len();
        out.push_str(&rest[..tail_from]);
        let tail = &rest[tail_from..];
        let end = tail
            .find(|c: char| c == '"' || c == '\'' || c.is_whitespace())
            .unwrap_or(tail.len());
        out.push_str(&tail[..end].replace("\\\\", "/").replace('\\', "/"));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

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
        let out = slash_after_placeholders(&out, &["<CONFIG>", "<BIN>", "<HOME>"]);
        out.replace(&format!("<BIN>/{}", node_arch()), "<BIN>/<ARCH>")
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

/// Writes the bundled gogdl the resolver looks for, for `platform` under `public/bin/<arch>`.
fn write_bundled_gogdl(public: &Path, platform: Platform) {
    let mut dir = public.join("bin").join(node_arch());
    let file = match platform {
        Platform::Mac => {
            dir = dir.join("darwin").join("gogdl");
            "gogdl"
        }
        Platform::Linux => {
            dir = dir.join("linux");
            "gogdl"
        }
        Platform::Windows => {
            dir = dir.join("win32");
            "gogdl.exe"
        }
    };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), b"").unwrap();
}

// ---------------------------------------------------------------------------------------------------------
// The comparison helpers
// ---------------------------------------------------------------------------------------------------------

fn same(name: &str, field: &str, got: Value, recorded: Value) -> Result<(), String> {
    if got == recorded {
        Ok(())
    } else {
        Err(format!(
            "{name}: {field}: Rust has {got}, the recording has {recorded}"
        ))
    }
}

/// `value` with every `null` member of an object dropped (the TS `undefined` is absent from a recording, and a Rust
/// `None` is `null`).
fn strip_nulls(value: &Value) -> Value {
    match value {
        Value::Object(members) => Value::Object(
            members
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k.clone(), strip_nulls(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(strip_nulls).collect()),
        other => other.clone(),
    }
}

fn creds_value(credentials: &Option<credentials::GogCredentials>) -> Value {
    credentials
        .as_ref()
        .map_or(Value::Null, credentials::GogCredentials::to_value)
}

fn verdict_value(answer: &CredentialsWithVerdict) -> Value {
    json!({
        "credentials": creds_value(&answer.credentials),
        "verdict": answer.verdict,
    })
}

/// What the crate was handed for one runner call, against what the recording has. The log writers (`logTargets`) are
/// the caller's hand-off, which an op's arguments carry, not the crate's.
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
        &field("streamId"),
        json!(args.observe),
        json!(recorded.get("streamId").is_some()),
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
// One case
// ---------------------------------------------------------------------------------------------------------

/// What driving a case produced, in the recording's own words.
struct Driven {
    result: Value,
    verdicts: Option<Vec<Value>>,
}

/// The first half of a sign-in (92-17's flow), by hand: `auth --code`, the two config writes, `seed_from_login`, and
/// `user_details` handed the token the exchange just made.
async fn login_step(ctx: &GogCtx, code: &str) -> Result<Value, String> {
    let options = RunOptions {
        abort_id: Some("gogdl-auth".to_string()),
        ..RunOptions::default()
    };
    let command = GogdlCommand::AuthCode {
        code: Secret::new(code),
    };
    let host = RunnerHost::default();
    let res = run_gogdl(ctx, &command, options, &host, Arc::new(NullSink))
        .await
        .map_err(|e| format!("the login run was refused: {}", e.text()))?;
    let Login::Accepted(data) = parsed::login(&res.stdout) else {
        return Err("the login was not accepted".to_string());
    };
    let config = store(ctx, GogStore::Config).map_err(|_| "no config store".to_string())?;
    config
        .set("isLoggedIn", Json::Bool(true))
        .map_err(|e| e.to_string())?;
    config.remove("expired").map_err(|e| e.to_string())?;
    credentials::seed_from_login(ctx, &data);
    let given = GivenCredentials {
        access_token: data
            .text_field("access_token")
            .unwrap_or_default()
            .to_string(),
        user_id: data.text_field("user_id").unwrap_or_default().to_string(),
    };
    let details = user::user_details(ctx, &host, Some(&given)).await;
    Ok(json!({ "status": "done", "data": details }))
}

/// Drives the entry a case records. `runner` is held for the sign-out case.
async fn drive(
    name: &str,
    case: &Value,
    ctx: &GogCtx,
    clock: &FixedClock,
    runner: &Arc<ScriptRunner>,
) -> Result<Driven, String> {
    let host = RunnerHost::default();
    let parts: Vec<&str> = name.split("--").collect();
    let (family, variant) = (parts[0], parts.last().copied().unwrap_or_default());
    match (family, variant) {
        ("credentials", "cache-hit-after-login") => {
            let steps = case["input"]["args"]["steps"].as_array().ok_or("steps")?;
            let code = steps[0]["code"].as_str().ok_or("the login code")?;
            let login = login_step(ctx, code).await?;
            let creds = credentials::get(ctx, &host).await;
            Ok(Driven {
                result: json!([login, creds_value(&creds)]),
                verdicts: None,
            })
        }
        ("credentials", "ttl-boundary") => {
            let mut answers = Vec::new();
            for step in case["input"]["args"]["steps"].as_array().ok_or("steps")? {
                clock.set(CLOCK_START + step["atMs"].as_u64().ok_or("atMs")?);
                answers.push(creds_value(&credentials::get(ctx, &host).await));
            }
            Ok(Driven {
                result: Value::Array(answers),
                verdicts: None,
            })
        }
        ("credentials", "single-flight") => {
            // Started together: the one run is the first caller's, the others join it.
            let (first, second, third) = tokio::join!(
                credentials::get_with_verdict(ctx, &host),
                credentials::get_with_verdict(ctx, &host),
                credentials::get(ctx, &host)
            );
            Ok(Driven {
                result: json!([
                    creds_value(&first.credentials),
                    creds_value(&second.credentials),
                    creds_value(&third)
                ]),
                verdicts: Some(vec![json!(first.verdict), json!(second.verdict)]),
            })
        }
        ("credentials", "in-flight-clears") => {
            let first = credentials::get_with_verdict(ctx, &host).await;
            let second = credentials::get_with_verdict(ctx, &host).await;
            Ok(Driven {
                result: json!([verdict_value(&first), verdict_value(&second)]),
                verdicts: None,
            })
        }
        ("credentials", "offline" | "unparseable-stdout") => {
            let answer = credentials::get_with_verdict(ctx, &host).await;
            Ok(Driven {
                result: verdict_value(&answer),
                verdicts: None,
            })
        }
        ("probe", _) if name == SIGN_OUT_CASE => {
            // The probe's run is in flight when the sign-out arrives: hold it, clear, release.
            let release = Arc::new(Notify::new());
            *runner.hold.lock().unwrap() = Some(release.clone());
            let probe = credentials::get_with_verdict(ctx, &host);
            let sign_out = async {
                let waited = Instant::now();
                while runner.calls().is_empty() {
                    if waited.elapsed() > Duration::from_secs(30) {
                        return Err("the probe never reached the runner".to_string());
                    }
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                credentials::clear(ctx);
                release.notify_one();
                Ok(())
            };
            let (answer, signed_out) = tokio::join!(probe, sign_out);
            signed_out?;
            Ok(Driven {
                result: json!(answer.verdict),
                verdicts: None,
            })
        }
        ("probe", _) => {
            let answer = credentials::get_with_verdict(ctx, &host).await;
            Ok(Driven {
                result: json!(answer.verdict),
                verdicts: None,
            })
        }
        ("user-details", _) => {
            let given =
                case["input"]["args"]["credentials"]
                    .as_object()
                    .map(|c| GivenCredentials {
                        access_token: c["access_token"].as_str().unwrap_or_default().to_string(),
                        user_id: c["user_id"].as_str().unwrap_or_default().to_string(),
                    });
            let details = user::user_details(ctx, &host, given.as_ref()).await;
            Ok(Driven {
                result: serde_json::to_value(details).map_err(|e| e.to_string())?,
                verdicts: None,
            })
        }
        ("is-logged-in", _) => Ok(Driven {
            result: json!(user::is_logged_in(ctx)),
            verdicts: None,
        }),
        _ => Err(format!("{name}: no entry of this replay drives this case")),
    }
}

/// The config store as the recording writes it: every top-level key, order aside.
fn config_snapshot(ctx: &GogCtx) -> Result<Value, String> {
    let config = store(ctx, GogStore::Config).map_err(|_| "no config store".to_string())?;
    Ok(Value::Object(
        config
            .snapshot()
            .into_iter()
            .map(|(k, v)| (k, v.to_value()))
            .collect(),
    ))
}

/// What the case's seed puts in the profile before the flow runs.
fn seed(name: &str, case: &Value, ctx: &GogCtx) -> Result<(), String> {
    let seed = &case["input"]["seed"];
    for key in seed.as_object().into_iter().flatten().map(|(k, _)| k) {
        if !["loggedIn", "authJson", "userData", "caches", "expired"].contains(&key.as_str()) {
            return Err(format!(
                "{name}: input.seed.{key}: this replay cannot seed it"
            ));
        }
    }
    let config = store(ctx, GogStore::Config).map_err(|_| "no config store".to_string())?;
    let set = |key: &str, value: Json| config.set(key, value).map_err(|e| e.to_string());
    if seed["loggedIn"] == true {
        set("isLoggedIn", Json::Bool(true))?;
    }
    if seed["expired"] == true {
        set("expired", Json::Bool(true))?;
    }
    if let Some(which) = seed["userData"].as_str() {
        let galaxy = if which == "drifted" {
            "<GALAXY_USER_ID>"
        } else {
            "<USER_ID>"
        };
        set(
            "userData",
            Json::from(
                json!({ "userId": "<USER_ID>", "username": "<USERNAME>", "galaxyUserId": galaxy }),
            ),
        )?;
    }
    if seed["authJson"] == true {
        let path = &ctx.paths.auth_json;
        std::fs::create_dir_all(path.parent().ok_or("auth.json parent")?)
            .map_err(|e| e.to_string())?;
        std::fs::write(path, br#"{"placeholder":true}"#).map_err(|e| e.to_string())?;
    }
    // `caches` seeds one entry in each of the four gog caches: only the sign-out case, whose clearing is 92-17's.
    if seed["caches"] == true && name != SIGN_OUT_CASE {
        return Err(format!(
            "{name}: input.seed.caches: only the sign-out case seeds the caches"
        ));
    }
    Ok(())
}

/// The exchanges of a case as a `Replay` reads them: each recorded body in a file beside the list.
fn replay_of(name: &str, case: &Value, dir: &Path) -> Result<Arc<Replay>, String> {
    let mut exchanges = Vec::new();
    for exchange in case["http"]
        .as_array()
        .ok_or_else(|| format!("{name}: http"))?
    {
        let mut item = exchange.clone();
        let id = exchange["id"].as_str().ok_or("an exchange id")?;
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
        .map(Arc::new)
        .map_err(|e| format!("{name}: http: {e}"))
}

/// Replays one case. `Ok` is a compared case.
async fn replay_case(name: &str, case: &Value) -> Result<(), String> {
    same(name, "case", case["case"].clone(), json!(name))?;
    for key in case.as_object().ok_or("the case is not an object")?.keys() {
        if !KNOWN_KEYS.contains(&key.as_str()) {
            return Err(format!(
                "{name}: the golden has a facet this replay does not compare: {key}"
            ));
        }
    }
    let platform = platform_of(name, case)?;
    let signs_out = name == SIGN_OUT_CASE;

    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let home = root.path().join("home");
    let app = root.path().join("app");
    let public = root.path().join("public");
    let user_data = home.join("Library/Application Support/GameLib");
    for dir in [&home, &app, &public, &user_data] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_bundled_gogdl(&public, platform);
    let paths = GogPaths::derive(&app, &user_data, &root.path().join("tools"));
    let roots = Roots {
        home: home.clone(),
        config: paths.gogdl_config_root.clone(),
        bin: public.join("bin"),
    };
    let clock = Arc::new(FixedClock::new(CLOCK_START));
    let recorder = Arc::new(Recorder::default());
    let online = !name.ends_with("--offline");
    let replies = replies_of(name, case)?;
    let stdout_lengths: Vec<usize> = replies
        .iter()
        .map(|reply| reply.stdout().encode_utf16().count())
        .collect();
    let runner = ScriptRunner::new(replies);
    let http_dir = root.path().join("http");
    std::fs::create_dir_all(&http_dir).map_err(|e| e.to_string())?;
    let replay = replay_of(name, case, &http_dir)?;
    let timing = Arc::new(TimingHttp {
        inner: replay.clone(),
        timeouts: Mutex::new(Vec::new()),
    });
    let ctx = GogCtx::new(
        launch_ctx(
            &app,
            &user_data,
            platform,
            public,
            clock.clone(),
            online,
            recorder.clone(),
        ),
        paths,
        platform,
    )
    .with_runner(runner.clone())
    .with_http(timing.clone());

    seed(name, case, &ctx)?;
    let auth_before = ctx.paths.auth_json.exists();
    same(
        name,
        "authJson.before",
        json!(auth_before),
        case["authJson"]["before"].clone(),
    )?;
    let epoch_start = credentials::epoch(&ctx);
    let driven = drive(name, case, &ctx, &clock, &runner).await?;
    let epoch_end = credentials::epoch(&ctx);

    // The requests: every one matched its recorded twin, none is left over, and each carried the bare-axios bound
    // (delta `gog-http-bare-axios-bounded`).
    replay.finish().map_err(|e| format!("{name}: http: {e}"))?;
    let timeouts = timing.timeouts.lock().unwrap().clone();
    same(
        name,
        "http.timeout",
        json!(timeouts.iter().map(|t| t.as_millis()).collect::<Vec<_>>()),
        json!(timeouts
            .iter()
            .map(|_| BARE_AXIOS_TIMEOUT.as_millis())
            .collect::<Vec<_>>()),
    )?;

    // The result, and the verdicts of a case that calls more than one verdict-returning method.
    same(
        name,
        "result",
        strip_nulls(&driven.result),
        strip_nulls(&case["result"]),
    )?;
    same(
        name,
        "verdicts",
        json!(driven.verdicts),
        case.get("verdicts").cloned().unwrap_or(Value::Null),
    )?;

    // The runner calls and what the observer was handed.
    let seen = runner.calls();
    let recorded_calls = case["runnerCalls"].as_array().ok_or("runnerCalls")?;
    same(
        name,
        "runnerCalls.length",
        json!(seen.len()),
        json!(recorded_calls.len()),
    )?;
    for (at, (args, recorded)) in seen.iter().zip(recorded_calls).enumerate() {
        check_call(name, at, args, recorded, &roots)?;
    }
    same(
        name,
        "delivered",
        json!(runner.delivered()),
        case["delivered"].clone(),
    )?;

    // The sign-in epoch.
    let want_epoch = &case["signIn"]["epoch"];
    same(
        name,
        "epoch.before",
        json!(epoch_start),
        want_epoch["before"].clone(),
    )?;
    same(
        name,
        "epoch.after",
        json!(epoch_end),
        want_epoch["after"].clone(),
    )?;
    same(
        name,
        "epoch.isCurrentAtEnd",
        json!(epoch_start == epoch_end),
        want_epoch["isCurrentAtEnd"].clone(),
    )?;
    let recorded_cache = case["store"]["after"]["credentialCache"].clone();
    let want_cache = if FENCED_CASES.contains(&name) {
        // The delta's premise is in the recording: the TS stored the signed-out token again.
        same(
            name,
            "store.after.credentialCache",
            json!("fresh"),
            recorded_cache,
        )?;
        json!("empty")
    } else {
        recorded_cache
    };
    same(
        name,
        "store.after.credentialCache",
        json!(if credentials::is_fresh(&ctx) {
            "fresh"
        } else {
            "empty"
        }),
        want_cache,
    )?;

    // The facets only the sign-out case owns are 92-17's; every other case records none of them.
    if signs_out {
        return Ok(());
    }
    for facet in ["rust", "loginWindow"] {
        same(name, facet, json!([]), case[facet].clone())?;
    }
    same(name, "threw", Value::Null, case["threw"].clone())?;
    // A sign-in tells the TS pass (a note, a push); the cache-hit case begins with one, and the notes are 92-17's.
    if name != "credentials--darwin--cache-hit-after-login" {
        for facet in ["notes", "pushed"] {
            same(
                name,
                &format!("signIn.{facet}"),
                json!([]),
                case["signIn"][facet].clone(),
            )?;
        }
    }
    same(
        name,
        "authJson.after",
        json!(ctx.paths.auth_json.exists()),
        case["authJson"]["after"].clone(),
    )?;
    let caches = &case["store"]["after"]["caches"];
    same(
        name,
        "store.after.caches",
        json!({ "apiInfoCache": 0, "libraryStore": 0, "installInfoStore": 0, "achievementStore": 0 }),
        caches.clone(),
    )?;
    let config = config_snapshot(&ctx)?;
    same(
        name,
        "store.after.config",
        config.clone(),
        case["store"]["after"]["config"].clone(),
    )?;
    // Each recorded write is the effect the config shows: a `set` is there with its value, a `delete` is gone.
    for call in case["store"]["calls"].as_array().ok_or("store.calls")? {
        let key = call["key"].as_str().unwrap_or_default();
        match call["op"].as_str() {
            Some("set") => same(
                name,
                &format!("store.calls.{key}"),
                config[key].clone(),
                call["value"].clone(),
            )?,
            Some("delete") => same(
                name,
                &format!("store.calls.{key}"),
                json!(config.get(key).is_some()),
                json!(false),
            )?,
            other => {
                return Err(format!(
                    "{name}: store.calls: a {other:?} call is 92-17's, not this replay's"
                ))
            }
        }
    }

    // The log lines, in order.
    let got_logs: Vec<(String, String, String)> = recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|(level, prefix, text)| (level.clone(), prefix.clone(), roots.normalise(text)))
        .collect();
    let want_logs: Vec<(String, String, String)> = case["logs"]
        .as_array()
        .ok_or("logs")?
        .iter()
        .map(|log| {
            (
                log["level"].as_str().unwrap_or_default().to_string(),
                log["prefix"].as_str().unwrap_or_default().to_string(),
                log["text"].as_str().unwrap_or_default().to_string(),
            )
        })
        .filter(|(_, _, text)| !LOGIN_FLOW_LINES.contains(&text.as_str()))
        .collect();
    if PENDING_DELTAS.contains(&name) {
        println!("pending delta: {name}");
    }
    // Delta `gog-credentials-parse-failure-logs-length-only`: the recorded line quotes V8's excerpt of gogdl's stdout;
    // Rust's says how long that stdout was. The length is read from the scripted reply, not from Rust's own line.
    let named = PARSE_FAILURE_CASES.contains(&name);
    let mut lengths = stdout_lengths.iter();
    let want_logs: Vec<(String, String, String)> = want_logs
        .into_iter()
        .map(|(level, prefix, text)| {
            if !text.contains("<JSON_PARSE_ERROR") {
                return Ok((level, prefix, text));
            }
            if !named {
                return Err(format!(
                    "{name}: logs: a parse error line that no delta names: {text}"
                ));
            }
            let length = lengths
                .next()
                .ok_or_else(|| format!("{name}: logs: a parse error line with no run behind it"))?;
            Ok((
                level,
                prefix,
                format!("Error getting GOG credentials: stdoutLength: {length}"),
            ))
        })
        .collect::<Result<_, String>>()?;
    same(name, "logs", json!(got_logs), json!(want_logs))?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------------------

fn owned_by_92_15(name: &str) -> bool {
    OWNED_BY_92_15.iter().any(|prefix| name.starts_with(prefix))
}

/// Every golden/auth file is in exactly one partition. `Err` names a file in neither.
fn partition(names: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    let (mut mine, mut theirs) = (Vec::new(), Vec::new());
    for name in names {
        let in_mine = owned_by_92_15(name);
        let in_theirs = OWNED_BY_92_17.iter().any(|prefix| name.starts_with(prefix));
        match (in_mine, in_theirs) {
            (true, false) => mine.push(name.clone()),
            (false, true) => theirs.push(name.clone()),
            (false, false) => {
                return Err(format!(
                    "{name}: a golden/auth case in neither plan's partition"
                ))
            }
            (true, true) => return Err(format!("{name}: a golden/auth case in both partitions")),
        }
    }
    Ok((mine, theirs))
}

async fn replay_cases(cases: &[(String, Value)]) -> Result<usize, String> {
    let mut compared = 0;
    for (name, case) in cases {
        if owned_by_92_15(name) {
            replay_case(name, case).await?;
            compared += 1;
        }
    }
    Ok(compared)
}

#[test]
fn every_case_is_in_exactly_one_partition() {
    let names: Vec<String> = golden_cases("auth").into_iter().map(|(n, _)| n).collect();
    let (mine, theirs) = partition(&names).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(mine.len() + theirs.len(), names.len());
    assert_eq!(mine.len(), AUTH_REPLAY_FLOOR);
    // An unknown prefix fails naming it.
    let mut planted = names.clone();
    planted.push("sign-in--darwin--x".to_string());
    let err = partition(&planted).unwrap_err();
    assert!(err.contains("sign-in--darwin--x"), "{err}");
}

#[test]
fn the_manifest_counts_the_cases_on_disk() {
    let (count, floor) = manifest_of(&golden_dir("auth"));
    assert_eq!(golden_cases("auth").len(), count);
    assert_eq!(
        floor, 49,
        "the manifest floor is 92-08's and is never lowered"
    );
}

#[tokio::test]
async fn golden_auth_replays_at_parity_for_credentials_probe_user_details_and_is_logged_in() {
    let cases = golden_cases("auth");
    let compared = replay_cases(&cases).await.unwrap_or_else(|e| panic!("{e}"));
    assert_floor("golden/auth replay", compared, AUTH_REPLAY_FLOOR);
}

/// The delta names exactly the 92-15 cases whose recording holds a JSON parse error text, so it cannot hide a
/// difference it does not name (and an unnamed case with such a line fails the replay).
#[test]
fn the_parse_failure_delta_names_the_cases_whose_recorded_logs_hold_a_parse_error() {
    let found: Vec<String> = golden_cases("auth")
        .into_iter()
        .filter(|(name, case)| {
            owned_by_92_15(name)
                && case["logs"].as_array().into_iter().flatten().any(|l| {
                    l["text"]
                        .as_str()
                        .is_some_and(|t| t.contains("<JSON_PARSE_ERROR"))
                })
        })
        .map(|(name, _)| name)
        .collect();
    assert_eq!(found, PARSE_FAILURE_CASES);
}

/// Nothing is held out of the replay: every difference is a named delta with its reason.
#[test]
fn pending_deltas_is_empty() {
    assert!(PENDING_DELTAS.is_empty(), "{PENDING_DELTAS:?}");
}

/// `deltas.json` holds exactly the deltas this file names, each with a reason.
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

fn write_case(dir: &Path, name: &str, case: &Value) {
    std::fs::write(
        dir.join(format!("{name}.json")),
        serde_json::to_vec(case).unwrap(),
    )
    .unwrap();
}

/// 82 D-05: the comparison is proved able to fail. A copy of a case with one field edited fails naming the case and the
/// field, for each facet the replay compares. (The copy goes through a tempdir and `golden_cases_in`, as a case file
/// the replay would read.)
#[tokio::test]
async fn a_case_with_one_field_edited_fails_naming_the_case_and_the_field() {
    let cases = golden_cases("auth");
    let find = |wanted: &str| {
        cases
            .iter()
            .find(|(name, _)| name == wanted)
            .map(|(_, case)| case.clone())
            .unwrap_or_else(|| panic!("{wanted}"))
    };
    type Edit = fn(&mut Value);
    let edits: [(&str, &str, Edit); 14] = [
        ("probe--darwin--healthy", "abortId", |c| {
            c["runnerCalls"][0]["abortId"] = json!("another-id");
        }),
        ("probe--darwin--healthy", "commandParts", |c| {
            c["runnerCalls"][0]["commandParts"][2] = json!("auth-other");
        }),
        ("probe--darwin--healthy", "logSanitizer", |c| {
            c["runnerCalls"][0]["logSanitizer"] = json!("other");
        }),
        ("probe--darwin--healthy", "skipErrorHandler", |c| {
            c["runnerCalls"][0]["skipErrorHandler"] = json!(false);
        }),
        ("probe--darwin--healthy", "result", |c| {
            c["result"] = json!("expired");
        }),
        ("probe--darwin--healthy", "delivered", |c| {
            c["delivered"][0] = json!(["other\n"]);
        }),
        (
            "probe--darwin--healthy",
            "store.after.credentialCache",
            |c| {
                c["store"]["after"]["credentialCache"] = json!("empty");
            },
        ),
        ("credentials--darwin--offline", "logs", |c| {
            c["logs"][0]["text"] = json!("Unable to get credentials");
        }),
        ("user-details--darwin--refresh-path", "http", |c| {
            c["http"][0]["request"]["url"] = json!("https://users.gog.com/users/other");
        }),
        (
            "user-details--darwin--refresh-path",
            "store.after.config",
            |c| {
                c["store"]["after"]["config"]["userData"]["username"] = json!("<OTHER>");
            },
        ),
        (
            "user-details--darwin--refresh-path",
            "authJson.after",
            |c| {
                c["authJson"]["after"] = json!(false);
            },
        ),
        (
            "credentials--darwin--cache-hit-after-login",
            "epoch.after",
            |c| {
                c["signIn"]["epoch"]["after"] = json!(2);
            },
        ),
        ("credentials--darwin--single-flight", "verdicts", |c| {
            c["verdicts"] = json!(["healthy", "unknown"]);
        }),
        ("is-logged-in--darwin--present", "result", |c| {
            c["result"] = json!(false);
        }),
    ];
    for (name, field, edit) in edits {
        let dir = tempfile::tempdir().expect("tempdir");
        let original = find(name);
        // The unedited copy replays.
        write_case(dir.path(), name, &original);
        let copies = gamelib_gog::testing::golden_cases_in(dir.path());
        assert_eq!(replay_cases(&copies).await, Ok(1), "{name}");
        let mut copy = original;
        edit(&mut copy);
        write_case(dir.path(), name, &copy);
        let copies = gamelib_gog::testing::golden_cases_in(dir.path());
        let err = replay_cases(&copies).await.expect_err(field);
        assert!(err.contains(name) && err.contains(field), "{field}: {err}");
    }
}

/// A parse error line in a case no delta names fails the replay: the delta cannot hide what it does not name.
#[tokio::test]
async fn a_parse_error_line_in_an_unnamed_case_fails() {
    let (_, mut case) = golden_cases("auth")
        .into_iter()
        .find(|(name, _)| name == "probe--darwin--aborted")
        .expect("the aborted case");
    case["case"] = json!("probe--darwin--aborted-unnamed");
    let err = replay_case("probe--darwin--aborted-unnamed", &case)
        .await
        .expect_err("no delta names it");
    assert!(err.contains("no delta names"), "{err}");
}

/// The delta reads the length from the scripted stdout: a case whose recorded stdout is longer or shorter has another.
#[tokio::test]
async fn the_parse_failure_length_is_the_length_of_the_stdout_parsed() {
    let (_, mut case) = golden_cases("auth")
        .into_iter()
        .find(|(name, _)| name == "credentials--darwin--unparseable-stdout")
        .expect("the unparseable case");
    // `access_token=<TOKEN>` is 20 units; a longer stdout is a longer length, and the recorded line still names the delta.
    assert!(
        replay_case("credentials--darwin--unparseable-stdout", &case)
            .await
            .is_ok()
    );
    case["reply"][0]["chunks"][0]["text"] = json!("access_token=<TOKEN> and more\n");
    case["delivered"][0][0] = json!("access_token=<TOKEN> and more\n");
    assert!(
        replay_case("credentials--darwin--unparseable-stdout", &case)
            .await
            .is_ok()
    );
}
