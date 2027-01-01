//! `gog_credentials` end to end over the real `gamelib-gog-stub` (92-15, D-17, D-20): concurrent callers share one
//! `gogdl auth` run, the TTL decides when the next one spawns, and no token reaches a log, an answer or an error.
//!
//! The stub is the user's alternative binary, so the crate resolves it as it resolves the real gogdl, and each case it
//! replays is a committed real transcript (`auth-refresh`, `auth-expired`) or a scripted one the test writes (D-05).
//! `Rig::spawn_count` counts the stub's spawns, one line per process, so "one run" is a measured fact.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::testing::FixedClock;
use gamelib_gog::auth::credentials::{self, get_with_verdict};
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::dispatch;
use gamelib_launch::runner::call_runner::RunnerHost;
use serde_json::{json, Value};

fn present_healthy() -> Value {
    json!({ "credentialsPresent": true, "verdict": "healthy" })
}

/// A rig whose clock the test moves by hand (the TTL cases).
fn timed_rig(clock: Arc<dyn Clock>) -> Rig {
    let home = gamelib_testutil::FakeHome::new("gog-credentials-stub-");
    let root = home.root().to_path_buf();
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altGogdlBin": STUB } }).to_string(),
    )
    .unwrap();
    let ctx = GogCtx::new(
        launch_ctx_timed(&root, &root, Shutdown::new(), None, None, clock),
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Linux,
    );
    Rig {
        home,
        tmp: tempfile::tempdir().unwrap(),
        ctx,
    }
}

fn host_of(rig: &Rig, case: &std::path::Path) -> RunnerHost {
    serde_json::from_value(rig.host(case)).unwrap()
}

fn sign_in_file(rig: &Rig) {
    let path = &rig.ctx.paths.auth_json;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, br#"{"placeholder":true}"#).unwrap();
}

/// The tracer (D-20): two concurrent `gog_credentials` over the real `auth-refresh` transcript make one spawn, both
/// answer present and healthy, and a third call is served from the cache.
#[tokio::test]
async fn concurrent_credentials_calls_share_one_stub_gogdl_auth() {
    // The transcript's token began at its `loginTime`, 1797012057.725317: the clock stands just after it, so the token
    // is alive whatever day the test runs.
    let rig = timed_rig(Arc::new(FixedClock::new(1_797_012_058_000)));
    let case = transcript("auth-refresh");
    let args = [rig.host(&case)];

    let (first, second) = tokio::join!(
        dispatch("gog_credentials", &args, &rig.ctx),
        dispatch("gog_credentials", &args, &rig.ctx)
    );
    assert_eq!(first, Ok(present_healthy()));
    assert_eq!(second, Ok(present_healthy()));
    assert_eq!(rig.spawn_count(), 1, "the two callers shared one run");
    // The argv `runRunnerCommand` builds: the auth config path first, then the one word.
    let argv = rig.recorded()["argv"].clone();
    assert_eq!(argv[0], "--auth-config-path");
    assert_eq!(argv[2], "auth");
    assert_eq!(argv.as_array().unwrap().len(), 3);

    let third = dispatch("gog_credentials", &args, &rig.ctx).await;
    assert_eq!(third, Ok(present_healthy()));
    assert_eq!(rig.spawn_count(), 1, "the cache answered the third call");
    assert!(credentials::is_fresh(&rig.ctx));
}

/// A `null` answer is not credentials, so it is never cached: two calls are two spawns. With gogdl's auth file present
/// the session is `expired`; without it, `unknown`.
#[tokio::test]
async fn a_null_answer_is_not_cached_and_is_expired_only_with_an_auth_file() {
    let rig = Rig::new();
    let case = transcript("auth-expired");
    let args = [rig.host(&case)];
    let unknown = json!({ "credentialsPresent": false, "verdict": "unknown" });

    assert_eq!(
        dispatch("gog_credentials", &args, &rig.ctx).await,
        Ok(unknown.clone()),
        "no auth file"
    );
    sign_in_file(&rig);
    let expired = json!({ "credentialsPresent": false, "verdict": "expired" });
    assert_eq!(
        dispatch("gog_credentials", &args, &rig.ctx).await,
        Ok(expired.clone())
    );
    assert_eq!(
        dispatch("gog_credentials", &args, &rig.ctx).await,
        Ok(expired)
    );
    assert_eq!(rig.spawn_count(), 3, "nothing was cached");
    assert!(!credentials::is_fresh(&rig.ctx));
}

/// Offline spawns nothing: the TS warning and an `unknown` verdict.
#[tokio::test]
async fn offline_spawns_nothing_and_says_so() {
    let (rig, log) = Rig::logged();
    rig.ctx.launch.engine.set_online(false);
    let case = transcript("auth-refresh");

    let answer = dispatch("gog_credentials", &[rig.host(&case)], &rig.ctx).await;

    assert_eq!(
        answer,
        Ok(json!({ "credentialsPresent": false, "verdict": "unknown" }))
    );
    assert_eq!(rig.spawn_count(), 0);
    assert!(
        log.all()
            .contains(&"WARNING [Gog] Unable to get credentials - app is offline".to_string()),
        "{:?}",
        log.all()
    );
}

/// The cache is fresh while `now - fetchedAt < expires_in * 1000 - 60000`: 3_539_999 ms hits, 3_540_000 ms spawns.
#[tokio::test]
async fn the_cache_ends_one_minute_before_the_stated_lifetime() {
    let clock = Arc::new(FixedClock::new(1_000_000));
    let rig = timed_rig(clock.clone());
    let case = transcript("auth-refresh");
    let args = [rig.host(&case)];

    dispatch("gog_credentials", &args, &rig.ctx).await.unwrap();
    assert_eq!(rig.spawn_count(), 1);
    clock.set(1_000_000 + 3_539_999);
    dispatch("gog_credentials", &args, &rig.ctx).await.unwrap();
    assert_eq!(rig.spawn_count(), 1, "one millisecond inside the lifetime");
    clock.set(1_000_000 + 3_540_000);
    dispatch("gog_credentials", &args, &rig.ctx).await.unwrap();
    assert_eq!(rig.spawn_count(), 2, "at the margin the cache is stale");
}

/// The lifetime is the token's own (`loginTime` + `expires_in`), not the fetch's: a token `gogdl auth` answers with ten
/// seconds left is one spawn for all the calls in those seconds, and is asked for again once it has ended.
#[tokio::test]
async fn a_token_fetched_in_its_last_seconds_is_not_kept_past_its_end() {
    const LOGIN_MS: u64 = 1_000_000_000;
    const END_MS: u64 = LOGIN_MS + 3_600_000;
    let clock = Arc::new(FixedClock::new(END_MS - 10_000));
    let rig = timed_rig(clock.clone());
    let case = scripted_case(
        rig.tmp.path(),
        "nearly-ended",
        "{\"access_token\": \"tok-PLANTED-5\", \"expires_in\": 3600, \"user_id\": \"1\", \"loginTime\": 1000000.0}\n",
        "",
        0,
    );
    let args = [rig.host(&case)];

    for _ in 0..3 {
        dispatch("gog_credentials", &args, &rig.ctx).await.unwrap();
        clock.advance(2_000);
    }
    assert_eq!(
        rig.spawn_count(),
        1,
        "the calls with more than five seconds left are one run"
    );

    clock.set(END_MS - 10_000 + 300_000);
    dispatch("gog_credentials", &args, &rig.ctx).await.unwrap();
    assert_eq!(rig.spawn_count(), 2, "the token had ended");
}

/// An `expires_in` that is not a number is never fresh: every call spawns (and the answer is still present).
#[tokio::test]
async fn a_non_number_expiry_is_never_fresh() {
    let rig = Rig::new();
    let case = scripted_case(
        rig.tmp.path(),
        "string-expiry",
        "{\"access_token\": \"tok-PLANTED-4\", \"expires_in\": \"3600\", \"user_id\": \"1\"}\n",
        "",
        0,
    );
    let args = [rig.host(&case)];

    for _ in 0..2 {
        assert_eq!(
            dispatch("gog_credentials", &args, &rig.ctx).await,
            Ok(present_healthy())
        );
    }
    assert_eq!(rig.spawn_count(), 2);
    assert!(!credentials::is_fresh(&rig.ctx));
}

/// T-92-71, T-92-72: a planted token is in no log line, no answer and no error, whether gogdl printed credentials or
/// something that is not JSON; a parse failure logs the length (a delta of the TS, which logged V8's quoted excerpt).
#[tokio::test]
async fn a_planted_token_is_in_no_log_answer_or_error() {
    const TOKEN: &str = "tok-PLANTED-3";
    // gogdl printed credentials.
    let (rig, log) = Rig::logged();
    let case = scripted_case(
        rig.tmp.path(),
        "planted-json",
        &format!("{{\"access_token\": \"{TOKEN}\", \"expires_in\": 3600, \"user_id\": \"1\"}}\n"),
        &format!("stderr {TOKEN}\n"),
        0,
    );
    let answer = dispatch("gog_credentials", &[rig.host(&case)], &rig.ctx)
        .await
        .unwrap();
    assert_eq!(answer, present_healthy());
    for line in log.all() {
        assert!(!line.contains(TOKEN), "{line}");
    }

    // gogdl printed text that is not JSON.
    let (rig, log) = Rig::logged();
    let case = scripted_case(rig.tmp.path(), "planted-text", &format!("{TOKEN}\n"), "", 0);
    let answer = dispatch("gog_credentials", &[rig.host(&case)], &rig.ctx)
        .await
        .unwrap();
    assert_eq!(
        answer,
        json!({ "credentialsPresent": false, "verdict": "unknown" })
    );
    assert!(!answer.to_string().contains(TOKEN));
    let lines = log.all();
    for line in &lines {
        assert!(!line.contains(TOKEN), "{line}");
    }
    let want = format!(
        "ERROR [] Error getting GOG credentials: stdoutLength: {}",
        TOKEN.len()
    );
    assert!(lines.contains(&want), "{lines:?}");
}

/// A run that cannot start (no binary) answers `unknown` and no credentials: the op never errors.
#[tokio::test]
async fn a_missing_binary_is_an_unknown_answer() {
    let rig = Rig::without_binary();
    let case = transcript("auth-refresh");

    let answer = dispatch("gog_credentials", &[rig.host(&case)], &rig.ctx).await;

    assert_eq!(
        answer,
        Ok(json!({ "credentialsPresent": false, "verdict": "unknown" }))
    );
    assert_eq!(rig.spawn_count(), 0);
}

/// (Assumption-delta 1) The fetch is a spawned task: the caller that started it can be dropped and a joiner is still
/// answered, and the run is still one.
#[tokio::test]
async fn a_dropped_caller_leaves_the_joiner_answered() {
    let rig = Rig::new();
    let case = transcript("auth-refresh");
    let host = host_of(&rig, &case);

    let starter = {
        let ctx = rig.ctx.clone();
        let host = host.clone();
        tokio::spawn(async move { get_with_verdict(&ctx, &host).await })
    };
    // The starter runs to its first await: the flight exists.
    tokio::task::yield_now().await;
    let joiner = {
        let ctx = rig.ctx.clone();
        let host = host.clone();
        tokio::spawn(async move { get_with_verdict(&ctx, &host).await })
    };
    tokio::task::yield_now().await;
    starter.abort();
    let _ = starter.await;

    let answer = tokio::time::timeout(Duration::from_secs(30), joiner)
        .await
        .expect("the joiner was answered")
        .unwrap();
    assert!(answer.credentials.is_some());
    assert_eq!(rig.spawn_count(), 1);
}

/// D-22: `gog_probe_session` answers `{credentialsPresent, verdict, epoch}` with the epoch captured before the fetch, so
/// a sign-out that moved it shows in the next answer.
#[tokio::test]
async fn gog_probe_session_carries_the_epoch_and_the_verdict() {
    let rig = Rig::new();
    let case = transcript("auth-refresh");
    let args = [rig.host(&case)];

    let first = dispatch("gog_probe_session", &args, &rig.ctx).await;
    assert_eq!(
        first,
        Ok(json!({ "credentialsPresent": true, "verdict": "healthy", "epoch": 0 }))
    );
    credentials::clear(&rig.ctx);
    let second = dispatch("gog_probe_session", &args, &rig.ctx).await;
    assert_eq!(
        second,
        Ok(json!({ "credentialsPresent": true, "verdict": "healthy", "epoch": 1 }))
    );
    assert_eq!(rig.spawn_count(), 2, "the clear emptied the cache");
}

/// D-22: the probe never errs: a gogdl that cannot be resolved is `unknown`, with the epoch.
#[tokio::test]
async fn gog_probe_session_never_errs() {
    let rig = Rig::without_binary();
    let case = transcript("auth-refresh");

    let answer = dispatch("gog_probe_session", &[rig.host(&case)], &rig.ctx).await;

    assert_eq!(
        answer,
        Ok(json!({ "credentialsPresent": false, "verdict": "unknown", "epoch": 0 }))
    );
}

/// `gog_is_logged_in` and `gog_user_details` read the config store; neither answers a credential, and an argument is
/// refused with the fixed text.
#[tokio::test]
async fn the_stored_account_ops_read_the_config_store() {
    use gamelib_gog::stores::{store, GogStore};
    use gamelib_store::json::Json;

    let rig = Rig::new();
    assert_eq!(
        dispatch("gog_is_logged_in", &[], &rig.ctx).await,
        Ok(json!(false))
    );
    assert_eq!(
        dispatch("gog_user_details", &[], &rig.ctx).await,
        Ok(Value::Null)
    );
    let config = store(&rig.ctx, GogStore::Config).unwrap();
    config.set("isLoggedIn", Json::Bool(true)).unwrap();
    config
        .set(
            "userData",
            Json::from(json!({ "userId": "1", "username": "n", "galaxyUserId": "1" })),
        )
        .unwrap();
    assert_eq!(
        dispatch("gog_is_logged_in", &[], &rig.ctx).await,
        Ok(json!(true))
    );
    assert_eq!(
        dispatch("gog_user_details", &[], &rig.ctx).await,
        Ok(json!({ "userId": "1", "username": "n", "galaxyUserId": "1" }))
    );
    for op in ["gog_is_logged_in", "gog_user_details"] {
        assert_eq!(
            dispatch(op, &[json!("/Users/someone/secret")], &rig.ctx).await,
            Err(format!("{op}:bad-args"))
        );
    }
}

/// `gog_user_details_refresh` offline logs and answers `null`, and starts no `gogdl auth`.
#[tokio::test]
async fn the_refresh_op_offline_answers_null_and_spawns_nothing() {
    let (rig, log) = Rig::logged();
    rig.ctx.launch.engine.set_online(false);
    let case = transcript("auth-refresh");

    let answer = dispatch("gog_user_details_refresh", &[rig.host(&case)], &rig.ctx).await;

    assert_eq!(answer, Ok(Value::Null));
    assert_eq!(rig.spawn_count(), 0);
    assert!(
        log.all()
            .contains(&"ERROR [Gog] Unable to login information, Heroic offline".to_string()),
        "{:?}",
        log.all()
    );
}

// ---------------------------------------------------------------------------------------------------------
// A sign-out or a sign-in while the fetch is in flight (delta `gog-credentials-put-fenced-by-sign-in-epoch`, T-92-73)
// ---------------------------------------------------------------------------------------------------------

/// A runner that holds each `gogdl auth` until the test releases it, then answers `stdout`. It spawns nothing: the
/// fetch is real, the process is not.
struct HeldRunner {
    entered: std::sync::atomic::AtomicUsize,
    release: tokio::sync::Notify,
    stdout: String,
}

impl HeldRunner {
    fn new(stdout: &str) -> Arc<HeldRunner> {
        Arc::new(HeldRunner {
            entered: std::sync::atomic::AtomicUsize::new(0),
            release: tokio::sync::Notify::new(),
            stdout: stdout.to_string(),
        })
    }

    fn entered(&self) -> usize {
        self.entered.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Waits until `n` runs have begun.
    async fn until_entered(&self, n: usize) {
        let waited = std::time::Instant::now();
        while self.entered() < n {
            assert!(
                waited.elapsed() < Duration::from_secs(30),
                "the fetch never began"
            );
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
}

impl gamelib_gog::runner::GogRunner for HeldRunner {
    fn run<'a>(
        &'a self,
        _args: gamelib_launch::runner::call_runner::RunnerCallArgs,
        _host: &'a RunnerHost,
        sink: Arc<dyn gamelib_launch::runner::stream::OutputSink>,
    ) -> gamelib_gog::runner::SeamFuture<'a, gamelib_launch::runner::call_runner::ExecResult> {
        Box::pin(async move {
            sink.chunk(gamelib_core::process::Pipe::Stdout, &self.stdout);
            self.entered
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.release.notified().await;
            gamelib_launch::runner::call_runner::ExecResult {
                stdout: self.stdout.trim().to_string(),
                stderr: String::new(),
                full_command: String::new(),
                error: None,
                abort: None,
            }
        })
    }
}

const FETCHED: &str = r#"{"access_token": "fetch-token", "user_id": "9", "expires_in": 3600}"#;

/// A sign-out while the fetch runs: the caller still gets the fetch's answer, and the cache stays empty (the TS stored
/// the signed-out token again).
#[tokio::test]
async fn a_clear_mid_fetch_leaves_the_cache_empty_and_the_waiter_answered() {
    let rig = Rig::new();
    let held = HeldRunner::new(FETCHED);
    let ctx = rig.ctx.clone().with_runner(held.clone());
    let host = RunnerHost::default();

    let waiter = {
        let (ctx, host) = (ctx.clone(), host.clone());
        tokio::spawn(async move { get_with_verdict(&ctx, &host).await })
    };
    held.until_entered(1).await;
    credentials::clear(&ctx);
    held.release.notify_one();
    let answer = waiter.await.unwrap();

    assert_eq!(
        answer.verdict,
        gamelib_gog::auth::probe::ProbeVerdict::Healthy
    );
    assert_eq!(
        answer.credentials.as_ref().and_then(|c| c.access_token()),
        Some("fetch-token"),
        "the waiter has what the fetch fetched"
    );
    assert!(
        !credentials::is_fresh(&ctx),
        "the signed-out token was not stored"
    );
    assert_eq!(credentials::epoch(&ctx), 1);
    // The next caller fetches again.
    held.release.notify_one();
    get_with_verdict(&ctx, &host).await;
    assert_eq!(held.entered(), 2);
    assert!(
        credentials::is_fresh(&ctx),
        "a fetch begun after the sign-out is stored"
    );
}

/// A sign-in while the fetch runs: the credentials the login seeded stay, the older fetch does not overwrite them, and
/// the waiter is still answered with the fetch's own.
#[tokio::test]
async fn a_login_seed_mid_fetch_keeps_the_logins_credentials() {
    use gamelib_gog::parse::output::{login, Login};

    let rig = Rig::new();
    let held = HeldRunner::new(FETCHED);
    let ctx = rig.ctx.clone().with_runner(held.clone());
    let host = RunnerHost::default();

    let waiter = {
        let (ctx, host) = (ctx.clone(), host.clone());
        tokio::spawn(async move { get_with_verdict(&ctx, &host).await })
    };
    held.until_entered(1).await;
    let Login::Accepted(data) = login(
        r#"{"access_token": "login-token", "refresh_token": "r", "user_id": "7", "expires_in": 3600}"#,
    ) else {
        panic!("the login text is accepted");
    };
    credentials::seed_from_login(&ctx, &data);
    held.release.notify_one();
    let answer = waiter.await.unwrap();

    assert_eq!(
        answer.credentials.as_ref().and_then(|c| c.access_token()),
        Some("fetch-token")
    );
    // The cache answers with the login's, and no second fetch is made for it.
    let cached = credentials::get(&ctx, &host).await;
    assert_eq!(
        cached.as_ref().and_then(|c| c.access_token()),
        Some("login-token")
    );
    assert_eq!(held.entered(), 1);
    assert_eq!(credentials::epoch(&ctx), 1);
}

// ---------------------------------------------------------------------------------------------------------
// A token `gogdl auth` answers in its last seconds: gogdl renews only an ended one, so the fetch asks once more
// ---------------------------------------------------------------------------------------------------------

const LOGIN_MS: u64 = 1_000_000_000;
const END_MS: u64 = LOGIN_MS + 3_600_000;

fn token_from(name: &str, login_ms: u64) -> String {
    format!(
        r#"{{"access_token": "{name}", "user_id": "9", "expires_in": 3600, "loginTime": {}}}"#,
        login_ms as f64 / 1000.0
    )
}

/// A runner that answers each `gogdl auth` at once with the next text, and the last one from then on.
struct ScriptedRunner {
    runs: std::sync::atomic::AtomicUsize,
    answers: Vec<String>,
}

impl ScriptedRunner {
    fn new(answers: Vec<String>) -> Arc<ScriptedRunner> {
        Arc::new(ScriptedRunner {
            runs: std::sync::atomic::AtomicUsize::new(0),
            answers,
        })
    }

    fn runs(&self) -> usize {
        self.runs.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl gamelib_gog::runner::GogRunner for ScriptedRunner {
    fn run<'a>(
        &'a self,
        _args: gamelib_launch::runner::call_runner::RunnerCallArgs,
        _host: &'a RunnerHost,
        sink: Arc<dyn gamelib_launch::runner::stream::OutputSink>,
    ) -> gamelib_gog::runner::SeamFuture<'a, gamelib_launch::runner::call_runner::ExecResult> {
        Box::pin(async move {
            let run = self.runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let stdout = self.answers[run.min(self.answers.len() - 1)].clone();
            sink.chunk(gamelib_core::process::Pipe::Stdout, &stdout);
            gamelib_launch::runner::call_runner::ExecResult {
                stdout,
                stderr: String::new(),
                full_command: String::new(),
                error: None,
                abort: None,
            }
        })
    }
}

/// A context whose clock stands `left_ms` before the old token's end, over `runner`.
fn ending_ctx(left_ms: u64, runner: Arc<ScriptedRunner>) -> (Rig, GogCtx) {
    let rig = timed_rig(Arc::new(FixedClock::new(END_MS - left_ms)));
    let ctx = rig.ctx.clone().with_runner(runner);
    (rig, ctx)
}

/// Starts a fetch and lets it reach its wait. The paused clock does not move while the test itself is ready to run.
async fn waiting_fetch(
    ctx: &GogCtx,
    runner: &ScriptedRunner,
) -> tokio::task::JoinHandle<Option<String>> {
    let waiter = {
        let ctx = ctx.clone();
        tokio::spawn(async move { token_of(&ctx).await })
    };
    for _ in 0..40 {
        tokio::task::yield_now().await;
    }
    assert_eq!(runner.runs(), 1);
    assert!(!waiter.is_finished(), "the fetch waits for the token's end");
    waiter
}

async fn token_of(ctx: &GogCtx) -> Option<String> {
    credentials::get(ctx, &RunnerHost::default())
        .await
        .and_then(|c| c.access_token().map(str::to_string))
}

/// The 65-minute 401: gogdl answers the old token 3 s before its end. The callers get the renewed one, asked for once the
/// old one has ended, and it is cached.
#[tokio::test(start_paused = true)]
async fn a_token_answered_in_its_last_seconds_is_renewed_before_anyone_gets_it() {
    let runner = ScriptedRunner::new(vec![token_from("old", LOGIN_MS), token_from("new", END_MS)]);
    let (_rig, ctx) = ending_ctx(3_000, runner.clone());

    let began = tokio::time::Instant::now();
    let (a, b) = tokio::join!(token_of(&ctx), token_of(&ctx));
    assert_eq!(a.as_deref(), Some("new"));
    assert_eq!(b.as_deref(), Some("new"));
    let waited = began.elapsed();
    assert!(waited >= Duration::from_secs(3), "{waited:?}");
    assert!(waited < Duration::from_secs(4), "{waited:?}");
    assert_eq!(runner.runs(), 2);

    assert_eq!(token_of(&ctx).await.as_deref(), Some("new"));
    assert_eq!(runner.runs(), 2, "the renewed token is cached");
}

/// One more run at most, even when gogdl answers the old token again.
#[tokio::test(start_paused = true)]
async fn a_token_gogdl_does_not_renew_is_asked_for_only_once_more() {
    let runner = ScriptedRunner::new(vec![token_from("old", LOGIN_MS)]);
    let (_rig, ctx) = ending_ctx(3_000, runner.clone());

    assert_eq!(token_of(&ctx).await.as_deref(), Some("old"));
    assert_eq!(runner.runs(), 2);
}

/// The exit ends the wait at once: the token in hand is the answer, no run is started and nothing is held.
#[tokio::test(start_paused = true)]
async fn the_shutdown_token_ends_the_wait_with_the_token_in_hand() {
    let runner = ScriptedRunner::new(vec![token_from("old", LOGIN_MS), token_from("new", END_MS)]);
    let (_rig, ctx) = ending_ctx(3_000, runner.clone());
    let began = tokio::time::Instant::now();
    let waiter = waiting_fetch(&ctx, &runner).await;

    ctx.shutdown().token().cancel();
    assert_eq!(waiter.await.unwrap().as_deref(), Some("old"));
    assert_eq!(began.elapsed(), Duration::ZERO);
    assert_eq!(runner.runs(), 1);
    assert!(ctx.shutdown().drain(Duration::from_millis(1)).is_empty());
}

/// A sign-out during the wait: the session the token was for is over, so gogdl is not asked again.
#[tokio::test(start_paused = true)]
async fn a_sign_out_during_the_wait_starts_no_second_run() {
    let runner = ScriptedRunner::new(vec![token_from("old", LOGIN_MS), token_from("new", END_MS)]);
    let (_rig, ctx) = ending_ctx(3_000, runner.clone());
    let waiter = waiting_fetch(&ctx, &runner).await;

    credentials::clear(&ctx);
    assert_eq!(waiter.await.unwrap().as_deref(), Some("old"));
    assert_eq!(runner.runs(), 1);
    assert!(!credentials::is_fresh(&ctx));
}
