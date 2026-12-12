//! The Rust replay of `golden/logout` (91.1-04 recorded it from the real `LegendaryUser.logout` over a scripted runner and
//! a recording login-window seam, D-10): every case, through `gamelib_legendary::auth::logout::logout`.
//!
//! A case names the seam script (`input.seam`: the cookie reads and clears per host and read number, the storage report,
//! the window label, the close answer), the runner script (`auth --delete`, then the fire-and-forget `cleanup`) and one
//! or two runs. The replay builds a context over a disposable profile with a `ScriptedRunner` (it spawns nothing), the
//! `RecordingLoginWindow` and a recording log sink, seeds what a sign-out has to remove (the stored account, the expiry
//! flag, the three caches, legendary's `user.json`), runs the logout, waits for the fire-and-forget `cleanup`, and
//! compares per run what the TS recorded: the runner calls (argv, runner, env, abort id, message prefix, log writers,
//! observes), the login-window calls (op, label, domain, names, read and clear number, answer), the log lines, the
//! order of window and runner calls, the store effects and the error or success.
//!
//! The golden's `signIn` field is not compared: `noteSignedOut('legendary')` stays in the TS handler (D-25, 91.1-12). Its
//! `seam.getOrThrow` calls and `rustInvocations` are TS wiring, not behaviour, and are not compared either. Its `userJson`
//! is what the oracle's runner hook did to a file (removing it when `auth --delete` ended cleanly); the replay's runner
//! wrapper does the same, so `user.json` is seeded and removed in step.
//!
//! `golden/logout/deltas.json` names the differences (Prohibition 2):
//! - `legendary-window-error-fixed-word`: where the TS logged or threw the JS `Error` the seam raised, Rust names the seam's
//!   fixed word (`failed` for a rejected call, `no-window` for a missing window), and an error message loses its `Error: `;
//! - `legendary-logout-failed-auth-delete-leaves-credentials`: a failed `auth --delete` that leaves `user.json` is reported
//!   as `legendary_logout:credentials-remain` once the cleanup ran, where the TS resolved with the account still there.
//!
//! Each comparison is proved able to fail by editing a copy of a case (82 D-05).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::login_window::LoginWindow;
use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_info::cache_view::CacheView;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_legendary::auth::logout::{logout_tracked, LogoutError, LOGOUT_ABORT_ID};
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::runner::{LegendaryRunner, SeamFuture};
use gamelib_legendary::stores::{GAME_INFO, INSTALL_INFO, LIBRARY};
use gamelib_legendary::testing::{
    golden_cases, golden_dir, manifest_of, Chunk, Fragmentation, Pipe, RecordingLoginWindow,
    RunnerScriptStep, ScriptedRunner, Transcript,
};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_store::table::row_for_key;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const SLICE: &str = "logout";
/// The cases `MANIFEST.json` counts (91.1-04's floor).
const CASE_FLOOR: usize = 17;
const TRACER: &str = "logout--mac--cookies-cleared";
const USER_JSON: &str = "{\"account_id\":\"oracle-account-id\"}\n";
/// The differences `deltas.json` names; the file holds exactly these.
const DELTAS: [&str; 2] = [
    "legendary-logout-failed-auth-delete-leaves-credentials",
    "legendary-window-error-fixed-word",
];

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

/// Wraps the scripted runner: notes each call on the shared timeline when it is made, and does what legendary's own run does
/// to its files (`auth --delete` that ran to the end removes `user.json`, as the oracle's hook did).
struct TimelineRunner {
    inner: Arc<ScriptedRunner>,
    timeline: Arc<Mutex<Vec<String>>>,
    user_json: PathBuf,
}

impl LegendaryRunner for TimelineRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        self.timeline
            .lock()
            .unwrap()
            .push(format!("runner {}", args.command_parts.join(" ")));
        let delete = args.command_parts == ["auth", "--delete"];
        let run = self.inner.run(args, host, sink);
        Box::pin(async move {
            let result = run.await;
            if delete && result.error.is_none() && result.abort.is_none() {
                let _ = std::fs::remove_file(&self.user_json);
            }
            result
        })
    }

    fn abort_run(&self, launch: &LaunchCtx, abort_id: &str) -> bool {
        self.inner.abort_run(launch, abort_id)
    }
}

fn launch_ctx(
    root: &Path,
    platform: &str,
    recorder: Arc<Recorder>,
    shutdown: Shutdown,
) -> Arc<LaunchCtx> {
    let (engine_platform, info_platform) = match platform {
        "windows" => (EnginePlatform::Windows, InfoPlatform::Windows),
        "linux" => (EnginePlatform::Linux, InfoPlatform::Linux),
        _ => (EnginePlatform::Mac, InfoPlatform::Mac),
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
            shutdown.clone(),
        )
        .with_online(true),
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
        shutdown,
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
    /// `None` for a case with no login window installed.
    window: Option<Arc<RecordingLoginWindow>>,
    timeline: Arc<Mutex<Vec<String>>>,
    shutdown: Shutdown,
}

/// A rig over `script` (the runner) and `seam` (the window script), on `platform` (`mac`, `linux`, `windows`).
fn build_rig(
    platform: &str,
    user_agent: &str,
    script: Vec<RunnerScriptStep>,
    seam: &Value,
    hang: Option<Arc<tokio::sync::Notify>>,
) -> Rig {
    let home = FakeHome::new("legendary-logout-");
    let root = home.root().to_path_buf();
    // The scripted runner never runs the binary, but the crate resolves it as it does the real one.
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
            .to_string(),
    )
    .unwrap();
    let recorder = Arc::new(Recorder::default());
    let shutdown = Shutdown::new();
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    let timeline = Arc::new(Mutex::new(Vec::new()));
    let scripted = ScriptedRunner::new(
        script,
        vec![(
            paths.config_dir.to_string_lossy().into_owned(),
            "<CONFIG>".to_string(),
        )],
    );
    let runner = Arc::new(TimelineRunner {
        inner: scripted.clone(),
        timeline: timeline.clone(),
        user_json: paths.user_json.clone(),
    });
    let mut ctx = LegendaryCtx::new(
        launch_ctx(&root, platform, recorder.clone(), shutdown.clone()),
        paths,
        match platform {
            "windows" => Platform::Windows,
            "linux" => Platform::Linux,
            _ => Platform::Mac,
        },
        false,
    )
    .with_runner(runner)
    .with_user_agent_fallback(user_agent.to_string());
    let window = if seam["seamMissing"] == true {
        None
    } else {
        let mut window = RecordingLoginWindow::from_script(seam).with_timeline(timeline.clone());
        if let Some(reached) = hang {
            window = window.hanging_on_reads(reached);
        }
        let window = Arc::new(window);
        let seam_window: Arc<dyn LoginWindow> = window.clone();
        ctx = ctx.with_login_window(seam_window);
        Some(window)
    };
    // What a sign-out has to remove.
    std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
    std::fs::write(&ctx.paths.user_json, USER_JSON).unwrap();
    for (row_key, dir, key, value) in [
        (
            "store/config",
            "store",
            "userInfo",
            Json::Str("seeded".into()),
        ),
        (
            "legendary_store/config",
            "legendary_store",
            "expired",
            Json::Bool(true),
        ),
    ] {
        let store = config_store(&ctx, row_key, dir);
        store.set(key, value).unwrap();
    }
    gamelib_legendary::stores::set_install_info(&ctx, "oracle-app", Json::Str("x".into())).unwrap();
    gamelib_legendary::stores::set_library(&ctx, Vec::new()).unwrap();
    gamelib_legendary::stores::set_game_info(&ctx, "oracle-app", Json::Str("x".into())).unwrap();
    Rig {
        _home: home,
        root,
        ctx,
        recorder,
        runner: scripted,
        window,
        timeline,
        shutdown,
    }
}

fn config_store(ctx: &LegendaryCtx, row_key: &str, dir: &str) -> Arc<gamelib_store::host::Store> {
    let engine = &ctx.launch.engine;
    engine
        .host
        .open_row(
            row_key_row(row_key),
            engine.paths.user_data.join(dir).join("config.json"),
        )
        .unwrap()
}

fn row_key_row(key: &str) -> &'static gamelib_store::table::TableRow {
    row_for_key(key).expect("a row of the store table")
}

fn leftovers(ctx: &LegendaryCtx) -> (bool, bool, usize) {
    let user_info = config_store(ctx, "store/config", "store")
        .get("userInfo")
        .is_some();
    let expired = config_store(ctx, "legendary_store/config", "legendary_store")
        .get("expired")
        .is_some();
    let engine = &ctx.launch.engine;
    let entries = [INSTALL_INFO, LIBRARY, GAME_INFO]
        .into_iter()
        .map(|params| {
            CacheView::open(
                &engine.host,
                &engine.paths.user_data,
                params,
                engine.clock.clone(),
            )
            .unwrap()
            .entries()
            .len()
        })
        .sum();
    (user_info, expired, entries)
}

fn host() -> RunnerHost {
    serde_json::from_value(json!({ "env": {}, "path": "" })).unwrap()
}

// ---------------------------------------------------------------------------------------------------------
// A case's plan
// ---------------------------------------------------------------------------------------------------------

fn step_of(step: &Value, hold: bool) -> RunnerScriptStep {
    let subcommand = step["argv"][0].as_str().expect("a step's subcommand");
    let base = match &step["transcript"] {
        Value::String(name) => RunnerScriptStep::for_subcommand(subcommand, name),
        Value::Object(inline) => {
            let chunks = inline["chunks"]
                .as_array()
                .expect("an inline transcript's chunks")
                .iter()
                .map(|c| Chunk {
                    pipe: match c["pipe"].as_str() {
                        Some("stdout") => Pipe::Stdout,
                        _ => Pipe::Stderr,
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
    let base = base.fragmented(Fragmentation::Recorded);
    if hold {
        base.held_after_first_piece()
    } else {
        base
    }
}

/// The runner script of a case. An aborted `auth --delete` is held after its first piece, so the abort lands mid-run.
fn runner_script(input: &Value) -> Vec<RunnerScriptStep> {
    let aborted = input["authDelete"] == "abort";
    input["runnerScript"]
        .as_array()
        .expect("runnerScript")
        .iter()
        .map(|step| step_of(step, aborted && step["argv"][0] == "auth"))
        .collect()
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
    }
}

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

/// The text Rust logs for a golden log line (`legendary-window-error-fixed-word`): the seam's JS `Error` message is the seam's
/// fixed `word`, and a verdict message loses its `Error: `.
fn expected_log(golden: &str, word: &str) -> String {
    const FIXED: [&str; 3] = [
        "cookie census read failed (non-fatal, evidence unavailable for this side): ",
        "Legendary logout cookie-clear step clearEpicStorage failed (continuing): ",
        "Legendary logout: cookie-clear window close failed (non-fatal): ",
    ];
    for marker in FIXED {
        if let Some(at) = golden.find(marker) {
            return format!("{}{word}", &golden[..at + marker.len()]);
        }
    }
    const FATAL: &str =
        "Legendary logout step clearEpicCookies FAILED (logout will report failure): ";
    if let Some(tail) = golden.strip_prefix(FATAL) {
        return format!("{FATAL}{}", expected_error(tail, word));
    }
    golden.to_string()
}

/// A golden `threw` or log tail as Rust words it: a verdict (`Error: Legendary logout: ...`) without the `Error: `, any other
/// error the seam's `word`.
fn expected_error(golden: &str, word: &str) -> String {
    match golden.strip_prefix("Error: ") {
        Some(message) if message.starts_with("Legendary logout:") => message.to_string(),
        _ => word.to_string(),
    }
}

/// What the golden's timeline says about the order of runner and window calls: the TS-only `seam.getOrThrow` is dropped.
fn call_order(timeline: &Value) -> Vec<String> {
    timeline
        .as_array()
        .expect("a timeline")
        .iter()
        .filter_map(Value::as_str)
        .filter(|entry| {
            (entry.starts_with("runner ") || entry.starts_with("seam."))
                && *entry != "seam.getOrThrow"
        })
        .map(str::to_string)
        .collect()
}

async fn settle_runs(
    rig: &Rig,
    aborted: bool,
) -> Result<Result<gamelib_legendary::auth::logout::LogoutOutcome, LogoutError>, String> {
    let host = host();
    let (result, cleanup) = if aborted {
        let run = logout_tracked(&rig.ctx, &host);
        let driver = async {
            let started = Instant::now();
            while rig.runner.held_runs() == 0 {
                if started.elapsed() > Duration::from_secs(30) {
                    return Err("the run never started".to_string());
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            rig.runner.abort(LOGOUT_ABORT_ID);
            Ok(())
        };
        let (ran, driven) = tokio::join!(run, driver);
        driven?;
        ran
    } else {
        logout_tracked(&rig.ctx, &host).await
    };
    cleanup.await.map_err(|e| format!("cleanup task: {e}"))?;
    Ok(result)
}

/// One golden case against the Rust logout.
async fn replay_case(id: &str, golden: &Value) -> Result<(), String> {
    check(golden["case"] == id, || {
        "the case field is not its id".to_string()
    })?;
    const KNOWN_KEYS: [&str; 4] = ["case", "platform", "input", "runs"];
    for key in golden
        .as_object()
        .ok_or("the case is not an object")?
        .keys()
    {
        check(KNOWN_KEYS.contains(&key.as_str()), || {
            format!("the golden has a facet this replay does not compare: {key}")
        })?;
    }
    let input = &golden["input"];
    let platform = golden["platform"].as_str().ok_or("platform")?;
    let seam = &input["seam"];
    let word = if seam["seamMissing"] == true {
        "no-window"
    } else {
        "failed"
    };
    let rig = build_rig(
        platform,
        input["userAgentFallback"]
            .as_str()
            .ok_or("userAgentFallback")?,
        runner_script(input),
        seam,
        None,
    );
    let aborted = input["authDelete"] == "abort";
    let runs = golden["runs"].as_array().ok_or("runs")?;

    let (mut runner_from, mut seam_from, mut log_from, mut order_from) = (0, 0, 0, 0);
    for (index, run) in runs.iter().enumerate() {
        let n = index + 1;
        let user_json_before = rig.ctx.paths.user_json.exists();
        check(run["userJson"]["before"] == user_json_before, || {
            format!(
                "run {n}: user.json present before: {user_json_before}, golden {}",
                run["userJson"]["before"]
            )
        })?;
        let result = settle_runs(&rig, aborted).await?;

        // The error or the success.
        let delete_left_credentials = input["authDelete"] == "error"
            && user_json_before
            && run["userJson"]["after"] == true
            && run["threw"].is_null();
        match (&result, run["threw"].as_str()) {
            (Ok(_), None) => {}
            (Err(LogoutError::CredentialsRemain), None) if delete_left_credentials => {}
            (Err(LogoutError::Cookies(got)), Some(threw)) => {
                let want = expected_error(threw, word);
                check(*got == want, || {
                    format!("run {n}: Rust threw {got:?}, golden {threw:?} (as {want:?})")
                })?;
            }
            (got, want) => {
                return Err(format!(
                    "run {n}: Rust answered {got:?}, golden threw {want:?}"
                ))
            }
        }
        if delete_left_credentials {
            check(rig.ctx.paths.user_json.exists(), || {
                format!("run {n}: the account file is gone yet the logout reported it remains")
            })?;
        }

        // Every call the runner saw, in the shape the TS recorded.
        check(rig.runner.misses().is_empty(), || {
            format!(
                "run {n}: unscripted runner calls: {:?}",
                rig.runner.misses()
            )
        })?;
        let got_calls = rig.runner.calls();
        let got_calls = Value::Array(got_calls[runner_from..].to_vec());
        runner_from += got_calls.as_array().unwrap().len();
        check(got_calls == run["runnerCalls"], || {
            format!(
                "run {n}: runner calls differ.\nRust:   {got_calls}\ngolden: {}",
                run["runnerCalls"]
            )
        })?;

        // Every call the login window saw.
        let want_seam: Vec<Value> = run["seamCalls"]
            .as_array()
            .ok_or("seamCalls")?
            .iter()
            .filter(|call| call["op"] != "getOrThrow")
            .cloned()
            .collect();
        let got_seam: Vec<Value> = rig
            .window
            .as_ref()
            .map(|w| w.calls()[seam_from..].to_vec())
            .unwrap_or_default();
        seam_from += got_seam.len();
        check(got_seam == want_seam, || {
            format!("run {n}: window calls differ.\nRust:   {got_seam:?}\ngolden: {want_seam:?}")
        })?;

        // The order of runner and window calls (the timeline's cross-source order).
        let got_order: Vec<String> = rig.timeline.lock().unwrap()[order_from..].to_vec();
        order_from += got_order.len();
        let want_order = call_order(&run["timeline"]);
        check(got_order == want_order, || {
            format!("run {n}: call order differs.\nRust:   {got_order:?}\ngolden: {want_order:?}")
        })?;

        // The log lines, in order.
        let want_logs = run["logs"].as_array().ok_or("logs")?;
        let all_logs = rig.recorder.lines.lock().unwrap().clone();
        let got_logs = &all_logs[log_from..];
        log_from += got_logs.len();
        check(want_logs.len() == got_logs.len(), || {
            format!(
                "run {n}: {} log lines, golden has {}: {got_logs:?}",
                got_logs.len(),
                want_logs.len()
            )
        })?;
        let root_text = rig.root.to_string_lossy().into_owned();
        for (want, (level, prefix, text)) in want_logs.iter().zip(got_logs) {
            let want_text = want["text"].as_str().ok_or("a log's text")?;
            check(
                want["level"] == level_name(*level)
                    && want["prefix"].as_str().unwrap_or("") == prefix.as_str()
                    && *text == expected_log(want_text, word),
                || format!("run {n}: log {text:?} at {level:?} ({prefix:?}), golden {want_text:?}"),
            )?;
            // Prohibition 1 (T-91.1-15): no path, no URL and no cookie value in a line.
            check(
                !text.contains(&root_text)
                    && !text.contains("://")
                    && !text.contains("oracle-fake-cookie-value"),
                || format!("run {n}: log line carries a path, a URL or a cookie value: {text:?}"),
            )?;
        }

        // What is left in the stores.
        let (user_info, expired, entries) = leftovers(&rig.ctx);
        let store = &run["store"];
        check(
            store["userInfoDeleted"] == true
                && store["expiredDeleted"] == true
                && store["cachesCleared"] == true
                && store["userInfoPresent"] == user_info
                && store["expiredPresent"] == expired
                && store["cacheEntries"] == entries,
            || {
                format!("run {n}: stores hold userInfo {user_info}, expired {expired}, {entries} cache entries; golden {store}")
            },
        )?;
        // The golden's user.json afterwards, but where Rust reported the account remains on purpose.
        if !delete_left_credentials {
            check(
                run["userJson"]["after"] == rig.ctx.paths.user_json.exists(),
                || {
                    format!(
                        "run {n}: user.json present after: {}, golden {}",
                        rig.ctx.paths.user_json.exists(),
                        run["userJson"]["after"]
                    )
                },
            )?;
        }
    }
    check(rig.runner.unconsumed().is_empty(), || {
        format!("unconsumed script steps: {:?}", rig.runner.unconsumed())
    })?;
    // Nothing is left holding the exit: every registrant is gone.
    check(
        rig.shutdown.drain(Duration::from_millis(100)).is_empty(),
        || "a registrant is still held after the logout".to_string(),
    )
}

/// Every case of the slice (`deltas.json` is the list of differences, not a case).
fn cases() -> Vec<(String, Value)> {
    golden_cases(SLICE)
        .into_iter()
        .filter(|(id, _)| id != "deltas")
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tracer_replays_the_mac_cookies_cleared_golden_end_to_end() {
    let (id, golden) = cases()
        .into_iter()
        .find(|(id, _)| id == TRACER)
        .expect("the tracer case");
    replay_case(&id, &golden)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_logout_golden_replays() {
    let mut failures = Vec::new();
    let all = cases();
    for (id, golden) in &all {
        if let Err(error) = replay_case(id, golden).await {
            failures.push(format!("{id}: {error}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} case(s) differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(
        all.len() >= CASE_FLOOR,
        "{} cases, the floor is {CASE_FLOOR}",
        all.len()
    );
}

/// The vacuous-pass guard: the manifest counts the files on disk and the floor is the one 91.1-04 recorded.
#[test]
fn the_manifest_counts_the_case_files_and_the_floor_holds() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, cases().len(), "MANIFEST count");
    assert_eq!(floor, CASE_FLOOR, "MANIFEST floor");
    assert!(count >= CASE_FLOOR);
}

/// A named edit of a golden case.
type Edit<'a> = (&'a str, &'a dyn Fn(&mut Value));

/// Each comparison can fail: the same cases, edited, are refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edited_case_fails_each_comparison() {
    let (id, golden) = cases().into_iter().find(|(id, _)| id == TRACER).unwrap();
    let edits: [Edit; 5] = [
        ("runner abort id", &|g| {
            g["runs"][0]["runnerCalls"][0]["abortId"] = json!("other")
        }),
        ("window call", &|g| {
            g["runs"][0]["seamCalls"][1]["originUrl"] = json!("https://elsewhere.test/")
        }),
        ("log text", &|g| {
            g["runs"][0]["logs"][0]["text"] = json!("changed")
        }),
        ("call order", &|g| {
            let timeline = g["runs"][0]["timeline"].as_array_mut().unwrap();
            timeline.swap(2, 4);
        }),
        ("store effect", &|g| {
            g["runs"][0]["store"]["userInfoPresent"] = json!(true)
        }),
    ];
    for (what, edit) in edits {
        let mut edited = golden.clone();
        edit(&mut edited);
        assert!(
            replay_case(&id, &edited).await.is_err(),
            "an edited {what} still replayed"
        );
    }
    // A case with no run replays nothing and is refused (its scripted steps are never used) rather than passed.
    let mut emptied = golden.clone();
    emptied["runs"] = json!([]);
    assert!(
        replay_case(&id, &emptied).await.is_err(),
        "a case with no run passed"
    );
}

#[test]
fn deltas_json_names_exactly_the_differences_this_replay_knows() {
    let text = std::fs::read_to_string(golden_dir(SLICE).join("deltas.json")).unwrap();
    let deltas: Value = serde_json::from_str(&text).unwrap();
    let mut keys: Vec<&str> = deltas
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, DELTAS);
    for (key, reason) in deltas.as_object().unwrap() {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key} has no reason"
        );
    }
}

/// The shutdown contract (T-91.1-18): cancelled while a window read is pending, the logout stops at that step, closes the
/// window it opened, still deletes the stored account and the expiry flag and clears the caches, and holds no registrant
/// past the exit budget. The cancelled `Shutdown` is private to the test, never `global()`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_mid_wipe_closes_the_window_cleans_up_and_releases_within_the_budget() {
    let golden = cases()
        .into_iter()
        .find(|(id, _)| id == "logout--linux--hidden-window")
        .expect("the linux case")
        .1;
    let input = &golden["input"];
    let reached = Arc::new(tokio::sync::Notify::new());
    let rig = build_rig(
        "linux",
        input["userAgentFallback"].as_str().unwrap(),
        runner_script(input),
        &input["seam"],
        Some(reached.clone()),
    );
    let ctx = rig.ctx.clone();
    let logout = tokio::spawn(async move { logout_tracked(&ctx, &host()).await });

    // The read is pending: the window is open, the account is still stored.
    tokio::time::timeout(Duration::from_secs(30), reached.notified())
        .await
        .expect("the wipe never reached its first cookie read");
    let (user_info, expired, _) = leftovers(&rig.ctx);
    assert!(user_info && expired, "the cleanup ran before the cancel");

    let started = Instant::now();
    let shutdown = rig.shutdown.clone();
    let held =
        tokio::task::spawn_blocking(move || shutdown.drain(ExitBudget::DEFAULT.drain_budget()))
            .await
            .unwrap();
    let (result, cleanup) = tokio::time::timeout(Duration::from_secs(5), logout)
        .await
        .expect("the logout did not end")
        .unwrap();
    cleanup.await.unwrap();

    assert!(held.is_empty(), "registrants still held: {held:?}");
    assert!(
        started.elapsed() < ExitBudget::DEFAULT.total,
        "released too late"
    );
    assert_eq!(result.unwrap_err(), LogoutError::Cancelled);
    let calls = rig.window.as_ref().unwrap().calls();
    let ops: Vec<&str> = calls.iter().map(|c| c["op"].as_str().unwrap()).collect();
    assert_eq!(ops, ["clearStorage", "open", "cookiesForDomain", "close"]);
    assert_eq!(
        calls[3]["label"], "oracle-window-1",
        "the opened window is the one closed"
    );
    assert_eq!(leftovers(&rig.ctx), (false, false, 0));
    let started_runs: Vec<Value> = rig.runner.calls();
    let argv: Vec<&Value> = started_runs.iter().map(|c| &c["commandParts"]).collect();
    assert_eq!(argv, [&json!(["auth", "--delete"]), &json!(["cleanup"])]);
}

// ---------------------------------------------------------------------------------------------------------
// debug/signed-out-installed-games-hidden: a sign-out keeps the installed titles' library entries
// ---------------------------------------------------------------------------------------------------------

/// A library entry as a refresh stores it, with the two fields this test cares about.
fn stored_entry(app_name: &str, is_installed: bool) -> Json {
    Json::from(json!({
        "app_name": app_name,
        "title": format!("Title of {app_name}"),
        "runner": "legendary",
        "is_installed": is_installed,
    }))
}

fn app_name_of(entry: &Json) -> String {
    match entry {
        Json::Obj(fields) => match fields.get("app_name") {
            Some(Json::Str(name)) => name.clone(),
            _ => panic!("a library entry without an app_name"),
        },
        _ => panic!("a library entry that is not an object"),
    }
}

async fn clean_logout_rig() -> Rig {
    let golden = cases()
        .into_iter()
        .find(|(id, _)| id == TRACER)
        .expect("the tracer case")
        .1;
    let input = &golden["input"];
    build_rig(
        golden["platform"].as_str().unwrap(),
        input["userAgentFallback"].as_str().unwrap(),
        runner_script(input),
        &input["seam"],
        None,
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_out_keeps_the_library_entries_of_the_installed_titles_and_only_those() {
    let rig = clean_logout_rig().await;
    // The persisted list a refresh wrote: two owned titles and two installed ones; one of the installed ones
    // is stored as not installed (the list lags the live install state, written only at a refresh).
    gamelib_legendary::stores::set_library(
        &rig.ctx,
        vec![
            stored_entry("owned-a", false),
            stored_entry("installed-a", true),
            stored_entry("owned-b", false),
            stored_entry("installed-lagging", false),
        ],
    )
    .unwrap();
    {
        let mut state = rig.ctx.library();
        for name in ["installed-a", "installed-lagging"] {
            state.installed_games.insert(
                name.to_string(),
                Json::from(json!({ "install_path": "/g" })),
            );
        }
        // The loaded entry is the current one and stands in for the stored one.
        state
            .library
            .insert("installed-a".to_string(), stored_entry("installed-a", true));
    }

    let (result, cleanup) = logout_tracked(&rig.ctx, &host()).await;
    cleanup.await.unwrap();
    result.expect("a clean sign-out");

    let kept: Vec<String> = gamelib_legendary::stores::get_library(&rig.ctx)
        .iter()
        .map(app_name_of)
        .collect();
    assert_eq!(kept, ["installed-a", "installed-lagging"]);
    // The account and every other cache are gone as before: the library list is the only entry left.
    let (user_info, expired, entries) = leftovers(&rig.ctx);
    assert!(!user_info && !expired, "the account must be gone");
    assert_eq!(entries, 1, "only the library list may hold an entry");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_out_with_no_installed_title_leaves_the_library_list_empty() {
    let rig = clean_logout_rig().await;
    gamelib_legendary::stores::set_library(
        &rig.ctx,
        vec![
            stored_entry("owned-a", false),
            stored_entry("owned-b", false),
        ],
    )
    .unwrap();

    let (result, cleanup) = logout_tracked(&rig.ctx, &host()).await;
    cleanup.await.unwrap();
    result.expect("a clean sign-out");

    assert!(gamelib_legendary::stores::get_library(&rig.ctx).is_empty());
    assert_eq!(leftovers(&rig.ctx), (false, false, 0));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_installed_title_with_no_entry_anywhere_is_left_out_not_invented() {
    let rig = clean_logout_rig().await;
    gamelib_legendary::stores::set_library(&rig.ctx, vec![stored_entry("owned-a", false)]).unwrap();
    rig.ctx.library().installed_games.insert(
        "installed-without-entry".to_string(),
        Json::from(json!({ "install_path": "/g" })),
    );

    let (result, cleanup) = logout_tracked(&rig.ctx, &host()).await;
    cleanup.await.unwrap();
    result.expect("a clean sign-out");

    assert!(gamelib_legendary::stores::get_library(&rig.ctx).is_empty());
}
