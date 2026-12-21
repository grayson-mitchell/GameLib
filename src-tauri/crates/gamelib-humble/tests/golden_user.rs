//! The Humble user flows, replayed against the TypeScript's recorded goldens (Phase 94, plan 27, D-03,
//! D-18, D-24): the login watch, reconnect, stop, the deadline and dead-API paths, disconnect, the three
//! state session probe, the health check, user details and the Humble arm of the sign-in verdict.
//!
//! A golden under `golden/user/<case>.json` is `{input, steps, seamCalls, requests, secretOps,
//! outcomeNotes, outcomePushes, pushes, fenceCalls, logs, result, stateBefore, stateAfter, keyringAfter}`,
//! with its recorded wire beside it (`recorded/user/<case>/exchanges.json`). The goldens carry no script,
//! so each case id has its scenario written here, mirroring the TypeScript script that recorded it
//! (`user.oracle.test.ts`). What the TypeScript recorded is never typed here:
//!
//! - the login window is a [`FakeWindow`] driven by the golden's own `seamCalls`: every call the Rust makes
//!   must be the next recorded call (op, arguments and the fake clock's time at the call) and it answers
//!   what the recording answered or threw. A call the TS did not make, a missing call or one out of order
//!   is a problem the case reports;
//! - the keyring is a [`GoldenSource`] over the golden's `secretOps`, with the same checks, plus that an
//!   `invalidateCache` in the recording means the call after it ran with the slot's cache cold;
//! - the session-status requests are served by a [`Replay`] pinned to the recorded requests (the
//!   `before the wire` failures the TS scripted are restated per case);
//! - the case's result, the pushes the renderer got, the frames the sidecar got (the TypeScript's
//!   `noteSignInSucceeded` and `noteSignedOut` calls are the two notes of the `humbleSignInChanged` frame),
//!   the sync fence's bumps, the keyring after it and the exact bytes of every Humble file after it are
//!   compared with the golden's; the number of warnings the Rust wrote equals the TS's;
//! - no log line carries a cookie or a stored value.
//!
//! The watch runs on a paused tokio clock: a case moves time only when its scenario does, one poll
//! interval at a time. A keyring call runs on the blocking pool, which tokio does not auto-advance time
//! across; between steps a scenario [`Env::settle`]s until nothing has called anything for a few cycles.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_humble::ctx::{
    CookieRead, HumbleCtx, HumbleLog, HumbleUi, LoginCookie, LoginFuture, LoginWindow,
    LoginWindowError, NavEvent, Platform, StorageClearReport, StorageCount,
};
use gamelib_humble::dispatch;
use gamelib_humble::http::{Http, HttpError, HttpFuture, Replay, Request};
use gamelib_humble::secrets::{CacheState, HumbleSecretSource, HumbleSecrets, HumbleSlot};
use gamelib_humble::stores::load_config;
use gamelib_humble::user::probe::{probe_session, ProbeOutcome, ProbeTrigger};
use gamelib_humble::user::sign_in::{apply_verdict, note_signed_in};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::task::JoinHandle;

/// The instant the TypeScript harness pinned its fake clock to; a recorded `atMs` is relative to it.
const BASE_MS: u64 = 1_795_521_600_000;

/// What no log line may carry: the recorded cookie values.
const NEVER_LOGGED: [&str; 2] = ["ory_session_fake", "REDACTED"];

/// One poll interval of the watch, in milliseconds.
const TICK_MS: u64 = 1500;

/// The watch's own deadline, in milliseconds.
const DEADLINE_MS: u64 = 600_000;

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

// ------------------------------------------------------------------------------------------------
// The golden
// ------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct Manifest {
    count: usize,
    floor: usize,
}

#[derive(Deserialize)]
struct Input {
    #[serde(rename = "keyringInitial", default)]
    keyring_initial: BTreeMap<String, String>,
}

#[derive(Deserialize, Clone)]
struct SeamCall {
    op: String,
    args: Vec<Value>,
    #[serde(rename = "atMs")]
    at_ms: u64,
    #[serde(default)]
    result: Option<Value>,
    #[serde(default)]
    threw: Option<String>,
}

#[derive(Deserialize, Clone)]
struct Recorded {
    op: String,
    slot: String,
    #[serde(default)]
    value: Option<String>,
    #[serde(rename = "atMs")]
    at_ms: u64,
    #[serde(default)]
    answered: Option<Value>,
    #[serde(default)]
    threw: Option<String>,
}

#[derive(Deserialize)]
struct RecordedNote {
    call: String,
}

#[derive(Deserialize)]
struct RecordedPush {
    channel: String,
    payload: Value,
}

#[derive(Deserialize)]
struct RecordedLog {
    level: String,
}

#[derive(Deserialize)]
struct Bytes {
    utf8: String,
}

#[derive(Deserialize)]
struct Case {
    input: Input,
    #[serde(rename = "seamCalls")]
    seam_calls: Vec<SeamCall>,
    #[serde(rename = "secretOps")]
    secret_ops: Vec<Recorded>,
    #[serde(rename = "outcomeNotes")]
    outcome_notes: Vec<RecordedNote>,
    pushes: Vec<RecordedPush>,
    #[serde(rename = "fenceCalls")]
    fence_calls: Vec<Value>,
    logs: Vec<RecordedLog>,
    #[serde(default)]
    result: Option<Value>,
    #[serde(rename = "stateBefore")]
    state_before: BTreeMap<String, Bytes>,
    #[serde(rename = "stateAfter")]
    state_after: BTreeMap<String, Bytes>,
    #[serde(rename = "keyringAfter")]
    keyring_after: BTreeMap<String, String>,
}

/// A verdict golden: `applySignInVerdict`'s Humble arm over a stored account.
#[derive(Deserialize)]
struct VerdictCase {
    input: VerdictInput,
    result: String,
    pushes: Vec<RecordedPush>,
    logs: Vec<String>,
    #[serde(rename = "expiredAfter")]
    expired_after: Value,
    #[serde(rename = "stateBefore")]
    state_before: BTreeMap<String, Bytes>,
    #[serde(rename = "stateAfter")]
    state_after: BTreeMap<String, Bytes>,
}

#[derive(Deserialize)]
struct VerdictInput {
    outcome: String,
    #[serde(rename = "epochMoves")]
    epoch_moves: bool,
}

// ------------------------------------------------------------------------------------------------
// The rig: a clock, the recorders and the fakes driven by the golden
// ------------------------------------------------------------------------------------------------

/// The fake clock: the golden's base instant plus the paused tokio clock's elapsed time.
struct TokioClock(tokio::time::Instant);

impl TokioClock {
    fn elapsed_ms(&self) -> u64 {
        self.0.elapsed().as_millis() as u64
    }
}

impl Clock for TokioClock {
    fn now_ms(&self) -> u64 {
        BASE_MS + self.elapsed_ms()
    }
}

/// Counts every call any fake or recorder saw, so a scenario can tell when nothing is moving.
#[derive(Default)]
struct Activity(AtomicUsize);

impl Activity {
    fn bump(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
struct Lines(Mutex<Vec<String>>);

struct RecordingLog {
    lines: Arc<Lines>,
    activity: Arc<Activity>,
}

impl RecordingLog {
    fn push(&self, level: &str, line: &str) {
        self.activity.bump();
        locked(&self.lines.0).push(format!("{level} {line}"));
    }
}

impl HumbleLog for RecordingLog {
    fn info(&self, line: &str) {
        self.push("info", line);
    }
    fn warn(&self, line: &str) {
        self.push("warn", line);
    }
    fn error(&self, line: &str) {
        self.push("error", line);
    }
}

/// What the renderer is pushed.
struct RecordingEmitter {
    events: Mutex<Vec<(String, Value)>>,
    activity: Arc<Activity>,
}

impl FrontendEmitter for RecordingEmitter {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        self.activity.bump();
        assert_eq!(args.len(), 1, "{channel}: one payload");
        locked(&self.events).push((channel.to_string(), args[0].clone()));
    }
}

/// What the sidecar is sent.
struct RecordingUi {
    frames: Mutex<Vec<(String, Value)>>,
    activity: Arc<Activity>,
}

impl HumbleUi for RecordingUi {
    fn notify(&self, _title: &str, _body: &str) {
        self.activity.bump();
    }
    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        self.activity.bump();
        assert_eq!(args.len(), 1, "{channel}: one payload");
        locked(&self.frames).push((channel.to_string(), args[0].clone()));
    }
}

/// The keyring account the TS recorded for a slot.
fn label(slot: HumbleSlot) -> &'static str {
    match slot {
        HumbleSlot::Session => "humble-session",
        HumbleSlot::Csrf => "humble-csrf",
    }
}

enum Step {
    /// The recording's `invalidateCache`: the next call on this slot sees a cold cache.
    Invalidate(String),
    Call(Recorded),
}

/// A keyring whose calls and answers are the golden's.
struct GoldenSource {
    script: Mutex<VecDeque<Step>>,
    slots: Mutex<BTreeMap<String, String>>,
    clock: Arc<TokioClock>,
    secrets: OnceLock<Arc<HumbleSecrets>>,
    problems: Mutex<Vec<String>>,
    activity: Arc<Activity>,
}

impl GoldenSource {
    fn new(case: &Case, clock: Arc<TokioClock>, activity: Arc<Activity>) -> GoldenSource {
        let script = case
            .secret_ops
            .iter()
            .map(|c| {
                if c.op == "invalidateCache" {
                    Step::Invalidate(c.slot.clone())
                } else {
                    Step::Call(c.clone())
                }
            })
            .collect();
        GoldenSource {
            script: Mutex::new(script),
            slots: Mutex::new(case.input.keyring_initial.clone()),
            clock,
            secrets: OnceLock::new(),
            problems: Mutex::new(Vec::new()),
            activity,
        }
    }

    fn problem(&self, text: String) {
        locked(&self.problems).push(text);
    }

    /// Consumes the recorded steps up to the call being made and checks it is the one recorded.
    fn next(&self, op: &str, slot: HumbleSlot, value: Option<&str>) -> Option<Recorded> {
        self.activity.bump();
        let mut cold = false;
        let recorded = {
            let mut script = locked(&self.script);
            loop {
                match script.pop_front() {
                    Some(Step::Invalidate(s)) if s == label(slot) => cold = true,
                    Some(Step::Invalidate(_)) => {}
                    Some(Step::Call(call)) => break Some(call),
                    None => break None,
                }
            }
        };
        let Some(recorded) = recorded else {
            self.problem(format!("unexpected extra call {op} {}", label(slot)));
            return None;
        };
        if recorded.op != op || recorded.slot != label(slot) {
            self.problem(format!(
                "call {op} {} where the TS made {} {}",
                label(slot),
                recorded.op,
                recorded.slot
            ));
        }
        if recorded.value.as_deref() != value {
            self.problem(format!("call {op} wrote a different value than the TS"));
        }
        let at = self.clock.elapsed_ms();
        if recorded.at_ms != at {
            self.problem(format!(
                "call {op} was made at {at} ms where the TS made it at {} ms",
                recorded.at_ms
            ));
        }
        if cold {
            if let Some(secrets) = self.secrets.get() {
                let state = secrets.cache_state(slot);
                if state != CacheState::Cold {
                    self.problem(format!(
                        "call {op} {}: the cache was {state:?}, not invalidated first",
                        label(slot)
                    ));
                }
            }
        }
        Some(recorded)
    }

    fn answer(recorded: Option<Recorded>) -> Result<Value, String> {
        match recorded {
            None => Err("unexpected".to_string()),
            Some(r) => match r.threw {
                Some(message) => Err(message),
                None => Ok(r.answered.unwrap_or(Value::Null)),
            },
        }
    }
}

impl HumbleSecretSource for GoldenSource {
    fn get(&self, slot: HumbleSlot) -> Result<Option<String>, String> {
        let recorded = self.next("keyring_get", slot, None);
        match GoldenSource::answer(recorded)? {
            Value::String(text) => Ok(Some(text)),
            _ => Ok(None),
        }
    }

    fn set(&self, slot: HumbleSlot, value: &str) -> Result<(), String> {
        let recorded = self.next("keyring_set", slot, Some(value));
        GoldenSource::answer(recorded)?;
        locked(&self.slots).insert(label(slot).to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, slot: HumbleSlot) -> Result<(), String> {
        let recorded = self.next("keyring_delete", slot, None);
        GoldenSource::answer(recorded)?;
        locked(&self.slots).remove(label(slot));
        Ok(())
    }

    fn available(&self) -> Result<bool, String> {
        let recorded = self.next("keyring_available", HumbleSlot::Session, None);
        Ok(GoldenSource::answer(recorded)? == Value::Bool(true))
    }
}

/// The login window, scripted by the golden's `seamCalls`. A call is checked when it is MADE (the watch
/// races each answer against its deadline, and the call has happened either way).
struct FakeWindow {
    script: Mutex<VecDeque<SeamCall>>,
    clock: Arc<TokioClock>,
    problems: Mutex<Vec<String>>,
    activity: Arc<Activity>,
    /// How long the nth `open` takes to resolve (the TS scripted a late `open` with a timer).
    open_delay: Option<Duration>,
}

type Answer = (Option<SeamCall>, Option<Duration>);

impl FakeWindow {
    fn made(&self, op: &str, args: Vec<Value>) -> Option<SeamCall> {
        self.activity.bump();
        let recorded = locked(&self.script).pop_front();
        let Some(recorded) = recorded else {
            locked(&self.problems).push(format!("unexpected extra seam call {op}"));
            return None;
        };
        if recorded.op != op {
            locked(&self.problems)
                .push(format!("seam call {op} where the TS made {}", recorded.op));
        } else if recorded.args != args {
            locked(&self.problems).push(format!(
                "seam call {op} with different arguments than the TS: {args:?} vs {:?}",
                recorded.args
            ));
        }
        let at = self.clock.elapsed_ms();
        if recorded.at_ms != at {
            locked(&self.problems).push(format!(
                "seam call {op} was made at {at} ms where the TS made it at {} ms",
                recorded.at_ms
            ));
        }
        Some(recorded)
    }

    fn reply(&self, op: &str, args: Vec<Value>, delay: Option<Duration>) -> Answer {
        (self.made(op, args), delay)
    }
}

/// The recorded answer, after its delay.
fn answered((recorded, delay): Answer) -> LoginFuture<Value> {
    Box::pin(async move {
        if let Some(delay) = delay {
            tokio::time::sleep(delay).await;
        }
        match recorded {
            None => Err(LoginWindowError("unexpected")),
            Some(call) => match call.threw {
                Some(_) => Err(LoginWindowError("failed")),
                None => Ok(call.result.unwrap_or(Value::Null)),
            },
        }
    })
}

fn typed<T: Send + 'static>(
    value: LoginFuture<Value>,
    parse: fn(&Value) -> Option<T>,
) -> LoginFuture<T> {
    Box::pin(async move {
        let value = value.await?;
        parse(&value).ok_or(LoginWindowError("malformed"))
    })
}

fn parse_read(value: &Value) -> Option<CookieRead> {
    let total = value.get("total")?.as_u64()?;
    let matched = value
        .get("matched")?
        .as_array()?
        .iter()
        .map(|c| LoginCookie {
            name: c["name"].as_str().unwrap_or_default().to_string(),
            domain: c["domain"].as_str().map(str::to_string),
            value: c["value"].as_str().unwrap_or_default().to_string(),
        })
        .collect();
    Some(CookieRead { total, matched })
}

fn parse_events(value: &Value) -> Option<Vec<NavEvent>> {
    value
        .as_array()?
        .iter()
        .map(|e| match e["event"].as_str()? {
            "started" => Some(NavEvent::Started),
            "finished" => Some(NavEvent::Finished),
            "closed" => Some(NavEvent::Closed),
            _ => None,
        })
        .collect()
}

fn parse_count(value: &Value) -> Option<StorageCount> {
    match value {
        Value::Number(n) => Some(StorageCount::Count(n.as_u64()?)),
        Value::String(s) if s == "unsupported" => Some(StorageCount::Unsupported),
        _ => None,
    }
}

fn parse_storage(value: &Value) -> Option<StorageClearReport> {
    Some(StorageClearReport {
        local_storage: parse_count(value.get("localStorage")?)?,
        session_storage: parse_count(value.get("sessionStorage")?)?,
        indexed_db: parse_count(value.get("indexedDB")?)?,
        caches: parse_count(value.get("caches")?)?,
        service_workers: parse_count(value.get("serviceWorkers")?)?,
    })
}

impl LoginWindow for FakeWindow {
    fn open(&self, url: String, visible: bool, user_agent: String) -> LoginFuture<String> {
        let reply = self.reply(
            "open",
            vec![
                json!(url),
                json!({ "visible": visible, "userAgent": user_agent }),
            ],
            self.open_delay,
        );
        typed(answered(reply), |v| v.as_str().map(str::to_string))
    }

    fn cookies(&self, label: String, host: String, names: Vec<String>) -> LoginFuture<CookieRead> {
        typed(
            answered(self.reply(
                "cookies",
                vec![json!(label), json!(host), json!(names)],
                None,
            )),
            parse_read,
        )
    }

    fn cookies_for_domain(
        &self,
        label: String,
        domain: String,
        names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        typed(
            answered(self.reply(
                "cookiesForDomain",
                vec![json!(label), json!(domain), json!(names)],
                None,
            )),
            parse_read,
        )
    }

    fn take_events(&self, label: String) -> LoginFuture<Vec<NavEvent>> {
        typed(
            answered(self.reply("takeEvents", vec![json!(label)], None)),
            parse_events,
        )
    }

    fn close(&self, label: String) -> LoginFuture<bool> {
        typed(
            answered(self.reply("close", vec![json!(label)], None)),
            Value::as_bool,
        )
    }

    fn clear_cookies(&self, label: String, domain: String) -> LoginFuture<u64> {
        typed(
            answered(self.reply("clearCookies", vec![json!(label), json!(domain)], None)),
            Value::as_u64,
        )
    }

    fn clear_storage(&self, origin: String, user_agent: String) -> LoginFuture<StorageClearReport> {
        typed(
            answered(self.reply("clearStorage", vec![json!(origin), json!(user_agent)], None)),
            parse_storage,
        )
    }
}

/// What a case runs as a request starts.
type RequestHook = Box<dyn Fn(usize) + Send>;

/// The HTTP seam over the recorded session-status requests, with the TS's scripted failures: a request
/// `before the wire` fails without reaching the recording, and a hook sees each request as it starts.
struct CaseHttp {
    inner: Arc<Replay>,
    calls: AtomicUsize,
    fail_before_the_wire: Vec<usize>,
    on_request: Mutex<Option<RequestHook>>,
    activity: Arc<Activity>,
}

impl Http for CaseHttp {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        Box::pin(async move {
            self.activity.bump();
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            if let Some(hook) = locked(&self.on_request).as_ref() {
                hook(n);
            }
            if self.fail_before_the_wire.contains(&n) {
                return Err(HttpError::Network("socket hang up".to_string()));
            }
            self.inner.send(request).await
        })
    }
}

// ------------------------------------------------------------------------------------------------
// The scenarios
// ------------------------------------------------------------------------------------------------

/// A watch a scenario began: the op's answer when it ends.
type Watch = JoinHandle<Result<Value, String>>;

/// What a scenario drives.
struct Env {
    ctx: HumbleCtx,
    activity: Arc<Activity>,
    /// A watch a scenario began and has not yet collected.
    watches: Mutex<Vec<Option<Watch>>>,
    /// End a watch by cancelling the shutdown token rather than by `humble_stop_login`.
    end_with_token: bool,
}

impl Env {
    /// Lets everything that can run, run: yields to the tasks and sleeps a moment for the blocking pool,
    /// until nothing has called anything for three cycles.
    async fn settle(&self) {
        let mut last = self.activity.count();
        let mut quiet = 0;
        for _ in 0..5_000 {
            tokio::task::yield_now().await;
            std::thread::sleep(Duration::from_millis(1));
            tokio::task::yield_now().await;
            let now = self.activity.count();
            if now == last {
                quiet += 1;
                if quiet >= 3 {
                    return;
                }
            } else {
                quiet = 0;
                last = now;
            }
        }
        panic!("the case never went quiet");
    }

    /// Moves the paused clock one poll interval at a time, settling after each, `count` times.
    async fn tick(&self, count: u32) {
        for _ in 0..count {
            tokio::time::advance(Duration::from_millis(TICK_MS)).await;
            self.settle().await;
        }
    }

    async fn advance(&self, ms: u64) {
        tokio::time::advance(Duration::from_millis(ms)).await;
        self.settle().await;
    }

    /// Starts a watch (`humble_start_login` or `humble_reconnect`) and lets its `open` be called. Returns
    /// the handle's index.
    async fn begin(&self, op: &'static str) -> usize {
        let ctx = self.ctx.clone();
        let handle = tokio::spawn(async move { dispatch(op, &[], &ctx).await });
        let index = {
            let mut watches = locked(&self.watches);
            watches.push(Some(handle));
            watches.len() - 1
        };
        self.settle().await;
        index
    }

    /// The finished watch's answer. A watch that has not ended is a failure of the scenario, never
    /// something to wait for (waiting would let the paused clock jump to its deadline).
    async fn collect(&self, index: usize) -> Value {
        self.settle().await;
        let handle = locked(&self.watches)[index]
            .take()
            .expect("a watch is collected once");
        assert!(
            handle.is_finished(),
            "the watch had not settled where the TS's had"
        );
        match handle.await.expect("the watch task did not panic") {
            Ok(answer) => answer,
            // Once the app is shutting down the op answers its shutdown refusal in place of the watch's
            // outcome; the watch itself ended silently (its seam calls and writes are what is compared).
            Err(refusal) if self.end_with_token && refusal.ends_with(":shutdown") => {
                json!({ "status": "waiting" })
            }
            Err(refusal) => panic!("the op answered {refusal}"),
        }
    }

    /// Ends the running watch the way the case says: the stop op, or the app's shutdown token.
    async fn end_watch(&self) {
        if self.end_with_token {
            self.ctx.shutdown.token().cancel();
        } else {
            self.op("humble_stop_login").await;
        }
    }

    async fn op(&self, op: &str) -> Value {
        dispatch(op, &[], &self.ctx)
            .await
            .unwrap_or_else(|e| panic!("{op}: {e}"))
    }
}

/// The scenario for one case id: the TS script that recorded it, over the Rust ops. `Some(delay)` as the
/// second element is how long the case's `open` takes to resolve.
async fn scenario(id: &str, env: &Env) -> Value {
    match id {
        // -- the login watch ---------------------------------------------------------------------
        "login-ory-session-authenticated" => watch(env, "humble_start_login", 2).await,
        "login-legacy-simpleauth-cookie-authenticated"
        | "login-ory-cookie-wins-over-legacy"
        | "login-no-csrf-cookie-is-not-fatal"
        | "login-csrf-read-failure-is-not-fatal"
        | "login-encryption-unavailable-flags-degraded"
        | "login-cookie-read-failure-aborts"
        | "login-nav-event-drain-failure-is-not-fatal"
        | "login-stop-during-validation-writes-nothing" => {
            watch(env, "humble_start_login", 1).await
        }
        "login-clears-a-stale-degraded-flag-and-expiry"
        | "login-reconnect-keeps-the-user-state" => watch(env, "humble_reconnect", 1).await,
        "login-anonymous-candidate-is-throttled-then-accepted" => {
            watch(env, "humble_start_login", 5).await
        }
        "login-rejection-log-collapses-and-heartbeats" => {
            watch(env, "humble_start_login", 25).await
        }
        "login-forced-revalidation-bypasses-the-throttle" => {
            let login = env.begin("humble_start_login").await;
            env.tick(1).await;
            env.op("humble_login_navigated").await;
            env.settle().await;
            env.collect(login).await
        }
        "login-nav-finished-event-forces-validation"
        | "login-window-closed-by-the-user-cancels" => watch(env, "humble_start_login", 2).await,
        "login-nav-finished-event-rearms-the-deadline" => {
            // Nine minutes in a finished navigation arrives; the watch is still waiting at eighteen
            // minutes and settles waiting at nineteen.
            watch(env, "humble_start_login", 360 + 1 + 359 + 1 + 60).await
        }
        "login-live-jar-without-a-candidate-ends-at-the-deadline" => {
            watch(env, "humble_start_login", (DEADLINE_MS / TICK_MS) as u32).await
        }
        "login-window-never-opens-ends-at-the-deadline" => {
            let login = env.begin("humble_start_login").await;
            env.tick((DEADLINE_MS / TICK_MS) as u32).await;
            env.advance(6000).await;
            env.collect(login).await
        }
        "login-dead-cookie-api-aborts-on-the-first-tick" => {
            watch(env, "humble_start_login", 3).await
        }
        "login-live-then-empty-jar-keeps-polling" => {
            let login = env.begin("humble_start_login").await;
            env.tick(4).await;
            env.end_watch().await;
            env.settle().await;
            env.collect(login).await
        }
        "login-window-open-failure" => {
            let login = env.begin("humble_start_login").await;
            env.collect(login).await
        }
        "login-validation-failure-is-transient-and-retried-at-once" => {
            watch(env, "humble_start_login", 2).await
        }
        "login-stop-while-watching" => {
            let login = env.begin("humble_start_login").await;
            env.tick(2).await;
            env.end_watch().await;
            env.settle().await;
            env.tick(2).await;
            env.collect(login).await
        }
        "login-stop-before-open-resolves-closes-the-orphan" => {
            let login = env.begin("humble_start_login").await;
            env.op("humble_stop_login").await;
            env.advance(2500).await;
            env.collect(login).await
        }
        "login-stop-and-navigation-relay-without-a-watch-do-nothing" => {
            env.op("humble_stop_login").await;
            env.op("humble_login_navigated").await;
            env.settle().await;
            json!({ "loggedIn": env.op("humble_is_logged_in").await })
        }
        "login-a-second-start-tears-down-the-first-watch" => {
            let first = env.begin("humble_start_login").await;
            env.settle().await;
            env.tick(1).await;
            let second = env.begin("humble_start_login").await;
            env.settle().await;
            env.tick(1).await;
            let first = env.collect(first).await;
            let second = env.collect(second).await;
            json!({ "first": first, "second": second })
        }
        // -- disconnect ----------------------------------------------------------------------------
        "disconnect-keyring-delete-failure-never-throws" => {
            env.op("humble_disconnect").await;
            // A read after the failed delete goes to the keyring, not a stale cache.
            let session = env.ctx.secrets.get(&env.ctx, HumbleSlot::Session).await;
            json!({ "sessionAfter": if session.is_empty() { Value::Null } else { json!(session) } })
        }
        "disconnect-signed-out-twice-is-harmless" => {
            env.op("humble_disconnect").await;
            env.op("humble_disconnect").await;
            Value::Null
        }
        id if id.starts_with("disconnect-") => {
            env.op("humble_disconnect").await;
            if id == "disconnect-wipes-credentials-and-keeps-the-user-state" {
                json!({ "loggedIn": env.op("humble_is_logged_in").await })
            } else {
                Value::Null
            }
        }
        // -- the probe, health and details ---------------------------------------------------------
        "probe-reads-the-secret-once" => {
            let first = probe(env, "boot-probe").await;
            let second = probe(env, "humble-health-check").await;
            json!({ "first": first, "second": second })
        }
        id if id.starts_with("probe-") => {
            json!({ "outcome": probe(env, "boot-probe").await })
        }
        id if id.starts_with("health-") => {
            json!({ "outcome": env.op("humble_check_health").await })
        }
        "user-details-after-sign-in" | "user-details-on-a-fresh-profile" => {
            json!({
                "isLoggedIn": env.op("humble_is_logged_in").await,
                "userDetails": env.op("humble_get_user_info").await,
            })
        }
        other => panic!("no scenario for golden {other}: add it beside its TypeScript script"),
    }
}

/// Begins a watch, ticks `ticks` times and collects it.
async fn watch(env: &Env, op: &'static str, ticks: u32) -> Value {
    let login = env.begin(op).await;
    env.tick(ticks).await;
    env.collect(login).await
}

/// The three-state probe under `trigger`: the outcome word. `probeSession` writes and pushes nothing (the
/// verdict is the sign-in probe's), so this is the probe itself, not the op that applies one.
async fn probe(env: &Env, trigger: &str) -> Value {
    let trigger = ProbeTrigger::parse(trigger).expect("a trigger");
    json!(probe_session(&env.ctx, trigger).await.word())
}

/// Per case: the session-status requests that failed before the wire, a hook that stops the watch as the
/// first request starts, and how long the window's `open` takes.
struct Script {
    fail_before_the_wire: Vec<usize>,
    stop_on_first_request: bool,
    open_delay: Option<Duration>,
    platform: Platform,
}

fn script_of(id: &str) -> Script {
    let mut script = Script {
        fail_before_the_wire: Vec::new(),
        stop_on_first_request: false,
        open_delay: None,
        platform: Platform::Linux,
    };
    match id {
        "login-validation-failure-is-transient-and-retried-at-once" => {
            script.fail_before_the_wire = vec![0];
        }
        "probe-network-failure-is-unknown-with-a-warning" => script.fail_before_the_wire = vec![0],
        "health-network-failure-changes-nothing" => script.fail_before_the_wire = vec![0],
        "login-stop-during-validation-writes-nothing" => script.stop_on_first_request = true,
        "login-window-never-opens-ends-at-the-deadline" => {
            script.open_delay = Some(Duration::from_millis(DEADLINE_MS + 5000));
        }
        "login-stop-before-open-resolves-closes-the-orphan" => {
            script.open_delay = Some(Duration::from_millis(2000));
        }
        "disconnect-on-macos-opens-the-cookie-window-on-humble" => script.platform = Platform::Mac,
        _ => {}
    }
    script
}

// ------------------------------------------------------------------------------------------------
// The replay
// ------------------------------------------------------------------------------------------------

fn write_state(home: &FakeHome, files: &BTreeMap<String, Bytes>) {
    for (rel, bytes) in files {
        let mut path = home.root().to_path_buf();
        for part in rel.split('/') {
            path.push(part);
        }
        fs::create_dir_all(path.parent().expect("a state file has a parent")).unwrap();
        fs::write(&path, bytes.utf8.as_bytes()).unwrap();
    }
}

fn read_state(home: &FakeHome, rel: &str) -> Option<String> {
    let mut path = home.root().to_path_buf();
    for part in rel.split('/') {
        path.push(part);
    }
    fs::read_to_string(path).ok()
}

/// The two notes the TS made, as the frames Rust sends the sidecar.
fn frame_of(note: &str) -> Value {
    match note {
        "noteSignInSucceeded" => json!({ "isLoggedIn": true, "note": "signedIn" }),
        "noteSignedOut" => json!({ "isLoggedIn": false, "note": "signedOut" }),
        other => panic!("an unknown TS note {other}"),
    }
}

/// What a replay of every case saw, for the floor.
#[derive(Default)]
struct Coverage {
    cases: usize,
    seam_calls: usize,
    secret_calls: usize,
    warned: usize,
    state_files: usize,
    notes: usize,
    ticks_of_the_deadline_cases: usize,
}

async fn replay(id: &str, case: &Case, coverage: &mut Coverage) -> Vec<String> {
    replay_ending(id, case, coverage, false).await
}

/// [`replay`], ending a watch the case stops with the shutdown token instead when `end_with_token`.
async fn replay_ending(
    id: &str,
    case: &Case,
    coverage: &mut Coverage,
    end_with_token: bool,
) -> Vec<String> {
    let mut failures = Vec::new();
    let script = script_of(id);
    let home = FakeHome::new("humble-user-golden-");
    write_state(&home, &case.state_before);

    let clock = Arc::new(TokioClock(tokio::time::Instant::now()));
    let activity = Arc::new(Activity::default());
    let source = Arc::new(GoldenSource::new(
        case,
        Arc::clone(&clock),
        Arc::clone(&activity),
    ));
    let window = Arc::new(FakeWindow {
        script: Mutex::new(case.seam_calls.iter().cloned().collect()),
        clock: Arc::clone(&clock),
        problems: Mutex::new(Vec::new()),
        activity: Arc::clone(&activity),
        open_delay: script.open_delay,
    });
    let lines = Arc::new(Lines::default());
    let emitter = Arc::new(RecordingEmitter {
        events: Mutex::new(Vec::new()),
        activity: Arc::clone(&activity),
    });
    let ui = Arc::new(RecordingUi {
        frames: Mutex::new(Vec::new()),
        activity: Arc::clone(&activity),
    });
    let recorded_dir = fixtures().join("recorded/user").join(id);
    let replay = Arc::new(
        Replay::from_recorded(&recorded_dir)
            .unwrap_or_else(|e| panic!("recording {}: {e}", recorded_dir.display())),
    );
    let http = Arc::new(CaseHttp {
        inner: Arc::clone(&replay),
        calls: AtomicUsize::new(0),
        fail_before_the_wire: script.fail_before_the_wire.clone(),
        on_request: Mutex::new(None),
        activity: Arc::clone(&activity),
    });
    let mut ctx = HumbleCtx::new(
        Arc::new(StoreHost::new()),
        home.root().to_path_buf(),
        clock.clone(),
        script.platform,
        Shutdown::new(),
        http.clone(),
    )
    .with_emitter(emitter.clone())
    .with_ui(ui.clone())
    .with_log(Arc::new(RecordingLog {
        lines: Arc::clone(&lines),
        activity: Arc::clone(&activity),
    }))
    .with_secrets(source.clone())
    .with_login(window.clone());
    // The TS's cases all ran with the one fixed Mac fallback, whatever the `isMac` override said.
    ctx.user_agent_fallback = gamelib_humble::user_agent::user_agent_fallback(Platform::Mac);
    let _ = source.secrets.set(Arc::clone(&ctx.secrets));
    let fence_before = ctx.sync_fence.current();

    if script.stop_on_first_request {
        let ctx = ctx.clone();
        *locked(&http.on_request) = Some(Box::new(move |n| {
            if n == 0 {
                ctx.login_watch.stop();
            }
        }));
    }

    let env = Env {
        ctx: ctx.clone(),
        activity: Arc::clone(&activity),
        watches: Mutex::new(Vec::new()),
        end_with_token,
    };
    let got = scenario(id, &env).await;
    env.settle().await;

    if got != case.result.clone().unwrap_or(Value::Null) {
        failures.push(format!(
            "{id}: result {got} where the TS recorded {}",
            case.result.clone().unwrap_or(Value::Null)
        ));
    }
    for problem in locked(&window.problems).iter() {
        failures.push(format!("{id}: {problem}"));
    }
    let left = locked(&window.script).len();
    if left != 0 {
        failures.push(format!(
            "{id}: {left} recorded seam call(s) were never made"
        ));
    }
    for problem in locked(&source.problems).iter() {
        failures.push(format!("{id}: {problem}"));
    }
    let left = locked(&source.script)
        .iter()
        .filter(|s| matches!(s, Step::Call(_)))
        .count();
    if left != 0 {
        failures.push(format!(
            "{id}: {left} recorded keyring call(s) were never made"
        ));
    }
    if *locked(&source.slots) != case.keyring_after {
        failures.push(format!(
            "{id}: the keyring ends with different slots than the TS's"
        ));
    }
    // The wire: every recorded request was made, and every request made had its twin. A request that
    // failed before the wire never reached the recording.
    if let Err(why) = replay.finish() {
        failures.push(format!("{id}: the recorded wire: {why}"));
    }

    let pushes: Vec<(String, Value)> = locked(&emitter.events).clone();
    let want: Vec<(String, Value)> = case
        .pushes
        .iter()
        .map(|p| (p.channel.clone(), p.payload.clone()))
        .collect();
    if pushes != want {
        failures.push(format!(
            "{id}: pushes {pushes:?} where the TS pushed {want:?}"
        ));
    }
    let frames: Vec<(String, Value)> = locked(&ui.frames).clone();
    let want_frames: Vec<(String, Value)> = case
        .outcome_notes
        .iter()
        .map(|n| ("humbleSignInChanged".to_string(), frame_of(&n.call)))
        .collect();
    if frames != want_frames {
        failures.push(format!(
            "{id}: frames {frames:?} where the TS's notes were {want_frames:?}"
        ));
    }
    let fenced = ctx.sync_fence.current() - fence_before;
    if fenced as usize != case.fence_calls.len() {
        failures.push(format!(
            "{id}: the sync fence was invalidated {fenced} time(s) where the TS did {}",
            case.fence_calls.len()
        ));
    }

    // A shutdown-ended watch writes one more line than a stopped one: the op's own "stopped by shutdown".
    let recorded_warns =
        case.logs.iter().filter(|l| l.level == "warn").count() + usize::from(end_with_token);
    let text = locked(&lines.0).clone();
    // The secret owner's per-call failure lines (a keyring read, write or delete that failed) are written
    // through its own logger in the TS, which this oracle's log list does not capture; its "memoized"
    // line is captured, so it counts.
    let warns = text
        .iter()
        .filter(|l| {
            l.starts_with("warn ") && !(l.starts_with("warn secret ") && !l.contains("memoized"))
        })
        .count();
    if warns != recorded_warns {
        failures.push(format!(
            "{id}: {warns} warning(s) where the TS wrote {recorded_warns}: {text:?}"
        ));
    }
    for value in NEVER_LOGGED {
        if text.iter().any(|line| line.contains(value)) {
            failures.push(format!("{id}: a log line carries a recorded cookie value"));
        }
    }

    for (rel, want) in &case.state_after {
        coverage.state_files += 1;
        match read_state(&home, rel) {
            Some(have) if have == want.utf8 => {}
            Some(_) => failures.push(format!("{id}: {rel} differs from the TS's bytes")),
            None => failures.push(format!("{id}: {rel} is missing")),
        }
    }

    coverage.cases += 1;
    coverage.seam_calls += case.seam_calls.len();
    coverage.secret_calls += case
        .secret_ops
        .iter()
        .filter(|c| c.op != "invalidateCache")
        .count();
    coverage.notes += case.outcome_notes.len();
    if recorded_warns > 0 {
        coverage.warned += 1;
    }
    if id.contains("deadline") {
        coverage.ticks_of_the_deadline_cases += 1;
    }
    failures
}

/// Every golden id under `golden/user`, checked against the manifest so a truncated set cannot pass.
fn all_ids() -> (Vec<String>, Manifest) {
    let dir = fixtures().join("golden/user");
    let manifest: Manifest =
        serde_json::from_str(&fs::read_to_string(dir.join("MANIFEST.json")).unwrap()).unwrap();
    let mut ids: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json") && n != "MANIFEST.json")
        .map(|n| n.trim_end_matches(".json").to_string())
        .collect();
    ids.sort();
    assert_eq!(
        ids.len(),
        manifest.count,
        "the manifest count and the golden files disagree: a truncated set must not pass"
    );
    assert!(manifest.count >= manifest.floor);
    (ids, manifest)
}

fn load_case(id: &str) -> Case {
    let text = fs::read_to_string(fixtures().join(format!("golden/user/{id}.json"))).unwrap();
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A paused-clock runtime for one case: time moves only when the scenario moves it.
fn run_paused<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .expect("a runtime")
        .block_on(future)
}

/// Every golden but the verdict ones, which have their own shape and replay ([`replay_verdict`]).
fn is_runnable(id: &str) -> bool {
    !id.starts_with("verdict-")
}

#[test]
fn the_tracer_sign_in_replays_through_the_login_watch_the_secrets_and_the_frame() {
    let id = "login-ory-session-authenticated";
    let case = load_case(id);
    let mut coverage = Coverage::default();
    let failures = run_paused(replay(id, &case, &mut coverage));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // The tracer's own claims: the window opened and closed once, both secrets were stored, one frame
    // told the sidecar, and one push told the renderer.
    assert_eq!(coverage.seam_calls, 7);
    assert_eq!(coverage.secret_calls, 3);
    assert_eq!(coverage.notes, 1);
}

#[test]
fn every_runnable_user_golden_replays() {
    let (ids, _manifest) = all_ids();
    let mut coverage = Coverage::default();
    let mut failures = Vec::new();
    for id in ids.iter().filter(|id| is_runnable(id)) {
        let case = load_case(id);
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_paused(replay(id, &case, &mut coverage))
        }));
        match ran {
            Ok(found) => failures.extend(found),
            Err(panic) => {
                let why = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                failures.push(format!("{id}: the scenario panicked: {why}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} replay failure(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(coverage.cases >= 1);
}

/// The app's shutdown token ends a running watch exactly as a stop does: the same seam calls (the window
/// closed), the same silent `waiting`, nothing stored, and the watch task is gone.
#[test]
fn a_cancelled_shutdown_token_ends_a_running_watch_and_closes_its_window() {
    for id in [
        "login-stop-while-watching",
        "login-live-then-empty-jar-keeps-polling",
    ] {
        let case = load_case(id);
        let mut coverage = Coverage::default();
        let failures = run_paused(replay_ending(id, &case, &mut coverage, true));
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        assert!(
            case.seam_calls.iter().any(|c| c.op == "close"),
            "{id}: the recorded stop closes the window"
        );
        assert_eq!(case.result, Some(json!({ "status": "waiting" })), "{id}");
    }
}

/// One verdict golden: the epoch captured, a sign-in landing in between when the case says so, the
/// verdict applied, and everything the TS recorded compared (result word, pushes, the one log line, the
/// flag, and the config file's bytes).
fn replay_verdict(id: &str) -> Vec<String> {
    let text = fs::read_to_string(fixtures().join(format!("golden/user/{id}.json"))).unwrap();
    let case: VerdictCase = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{id}: {e}"));
    let mut failures = Vec::new();
    let home = FakeHome::new("humble-verdict-golden-");
    write_state(&home, &case.state_before);

    let activity = Arc::new(Activity::default());
    let lines = Arc::new(Lines::default());
    let emitter = Arc::new(RecordingEmitter {
        events: Mutex::new(Vec::new()),
        activity: Arc::clone(&activity),
    });
    let ctx = HumbleCtx::new(
        Arc::new(StoreHost::new()),
        home.root().to_path_buf(),
        Arc::new(TestClock),
        Platform::Linux,
        Shutdown::new(),
        Arc::new(gamelib_humble::http::NoHttp),
    )
    .with_emitter(emitter.clone())
    .with_log(Arc::new(RecordingLog {
        lines: Arc::clone(&lines),
        activity,
    }));

    let outcome = match case.input.outcome.as_str() {
        "expired" => ProbeOutcome::Expired,
        "healthy" => ProbeOutcome::Healthy,
        "unknown" => ProbeOutcome::Unknown,
        other => panic!("{id}: an unknown outcome {other}"),
    };
    let epoch = ctx.sign_in.capture();
    if case.input.epoch_moves {
        note_signed_in(&ctx);
    }
    let result = apply_verdict(&ctx, outcome, epoch);

    if result.word() != case.result {
        failures.push(format!(
            "{id}: verdict {} where the TS recorded {}",
            result.word(),
            case.result
        ));
    }
    let pushes: Vec<(String, Value)> = locked(&emitter.events).clone();
    let want: Vec<(String, Value)> = case
        .pushes
        .iter()
        .map(|p| (p.channel.clone(), p.payload.clone()))
        .collect();
    if pushes != want {
        failures.push(format!(
            "{id}: pushes {pushes:?} where the TS pushed {want:?}"
        ));
    }
    let info: Vec<String> = locked(&lines.0)
        .iter()
        .filter_map(|l| l.strip_prefix("info ").map(str::to_string))
        .collect();
    if info != case.logs {
        failures.push(format!(
            "{id}: log lines {info:?} where the TS wrote {:?}",
            case.logs
        ));
    }
    let expired = load_config(&ctx).ok().and_then(|c| c.expired);
    let expired_json = match expired {
        Some(flag) => Value::Bool(flag),
        None => Value::Null,
    };
    if expired_json != case.expired_after {
        failures.push(format!(
            "{id}: expired is {expired_json} where the TS left {}",
            case.expired_after
        ));
    }
    for (rel, want) in &case.state_after {
        match read_state(&home, rel) {
            Some(have) if have == want.utf8 => {}
            Some(_) => failures.push(format!("{id}: {rel} differs from the TS's bytes")),
            None => failures.push(format!("{id}: {rel} is missing")),
        }
    }
    failures
}

/// The fixed clock a verdict case runs on (no verdict reads time).
struct TestClock;

impl Clock for TestClock {
    fn now_ms(&self) -> u64 {
        BASE_MS
    }
}

/// Every golden of the slice replays: the 60 flows through the scripted window and the ten verdicts.
/// The count is the manifest's, so a truncated set cannot pass.
#[test]
fn every_user_golden_in_the_manifest_replays() {
    let (ids, manifest) = all_ids();
    let mut coverage = Coverage::default();
    let mut failures = Vec::new();
    let mut verdicts = 0;
    for id in &ids {
        if id.starts_with("verdict-") {
            verdicts += 1;
            failures.extend(replay_verdict(id));
            continue;
        }
        let case = load_case(id);
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_paused(replay(id, &case, &mut coverage))
        }));
        match ran {
            Ok(found) => failures.extend(found),
            Err(panic) => {
                let why = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                failures.push(format!("{id}: the scenario panicked: {why}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} replay failure(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(coverage.cases + verdicts, manifest.count);
    assert_eq!(verdicts, 10, "the ten verdict goldens ran");
    assert!(coverage.cases >= 60, "the flows ran");
    assert!(coverage.warned >= 10, "the failure cases warned");
    assert!(coverage.state_files >= 100, "the bytes were compared");
}
