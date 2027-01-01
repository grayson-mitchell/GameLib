//! The `gogdl auth` credential cache and its one in-flight fetch (`GOGUser.getCredentials` and
//! `getCredentialsWithVerdict`, `gog/user.ts`; `createGogCredentialCache`, `gog/gogRuntime.ts`), in Rust (92-15, D-17).
//!
//! **TTL.** A credentials object is kept for the lifetime GOG states for it, less a safety margin, and that lifetime is
//! the token's own: it starts at the `loginTime` gogdl writes (seconds), not at the fetch, because `gogdl auth` renews
//! only a token that has already ended and so can answer one with seconds left. In milliseconds, `start` is the smaller
//! of `loginTime * 1000` and `fetchedAt` (`fetchedAt` when there is no usable `loginTime`: none, not a number, or 0 or
//! below). The smaller guards only against a clock set back past `loginTime`: a smaller step back keeps the token that
//! much longer (`gogdl` reads the same clock and would not renew earlier either). `end = start + expires_in * 1000`,
//! and the token is fresh while `now < end - 60000`. One exception: a token that was itself fetched at or after
//! `end - 60000` is fresh until `end - 5000`. gogdl had nothing newer to give then, and without this every call in the last
//! minute would run it again. An `expires_in` that is not a number is never fresh. Offline, nothing is spawned: the
//! answer is the TS warning and an `unknown` verdict.
//!
//! **Last seconds.** A token handed out just before its end reaches GOG after it and gets a 401, and gogdl cannot renew
//! early. So when `gogdl auth` answers a token that ends within 5 s, or that ended while it ran, the fetch waits for the
//! end and runs it once more, never twice. The shutdown token ends the wait, and after a sign-in or a sign-out during it
//! nothing more is run: either way the callers get the first answer.
//!
//! **Sign-out.** A fetch remembers the sign-in epoch it began under and stores its token only if that is still the epoch
//! (delta `gog-credentials-put-fenced-by-sign-in-epoch`): a sign-out or a sign-in while it runs fences it, and its
//! callers are still answered with what it fetched.
//!
//! **Single flight.** Every caller that finds the cache stale joins the one fetch in flight or starts it. The fetch is a
//! spawned task, not a part of the first caller's future, so a caller that is dropped (an op cancelled by shutdown, a
//! client that went away) leaves the joiners answered. The task holds a `gog-credentials` [`Shutdown`] registrant for
//! exactly as long as it runs and races the shutdown token, so a `gogdl auth` in flight when the app exits is ended
//! inside the drain budget and leaves no orphan (D-17). No `std` lock is held across an await: the cache and the slot
//! are each a short critical section, and the answer travels on a `tokio::sync::watch` channel.
//!
//! **Secrets.** gogdl's stdout is a token-exchange object: it is never logged, answered or put in an error. A parse
//! failure logs the text's length and nothing else (T-92-72). [`GogCredentials`] is `<redacted>` in `Debug`, and the ops
//! built on this module answer whether credentials are present, never the credentials.
//!
//! [`Shutdown`]: gamelib_core::shutdown::Shutdown

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_knownfix::jsvalue::JsValue;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use serde_json::Number;
use tokio::sync::watch;

use super::probe::{classify_gogdl_auth, Capture, GogdlAuthRun, ProbeVerdict};
use crate::command::GogdlCommand;
use crate::ctx::GogCtx;
use crate::parse::output::{self, Credentials};
use crate::runner::{run_gogdl, RunOptions};

/// The id the TS abort registry ends the `gogdl auth` fetch by (`callAbortController('gogdl-get-credentials')`): the
/// sign-in probe's bound uses it.
pub const ABORT_ID: &str = "gogdl-get-credentials";

/// `CREDENTIALS_EXPIRY_SAFETY_MARGIN_MS`.
const EXPIRY_SAFETY_MARGIN_MS: f64 = 60_000.0;

/// How long before its end a token is no longer handed out: a request made with it could reach GOG after the end.
const LAST_SECONDS_MS: f64 = 5_000.0;

/// What `gogdl auth` printed, kept when it was a token-exchange object (truthy JSON).
#[derive(Clone, PartialEq)]
pub struct GogCredentials {
    value: JsValue,
}

impl std::fmt::Debug for GogCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

impl GogCredentials {
    /// A string field of the object. Never log what this returns.
    fn text_field(&self, key: &str) -> Option<&str> {
        match output::property(&self.value, key) {
            Some(JsValue::String(text)) => Some(text),
            _ => None,
        }
    }

    /// `credentials.access_token`. Never log it.
    pub fn access_token(&self) -> Option<&str> {
        self.text_field("access_token")
    }

    /// `credentials.refresh_token`. Never log it (comet's argv, 92-24).
    pub fn refresh_token(&self) -> Option<&str> {
        self.text_field("refresh_token")
    }

    /// `credentials.user_id`.
    pub fn user_id(&self) -> Option<&str> {
        self.text_field("user_id")
    }

    /// `credentials.expires_in`, in seconds, when it is a number.
    pub fn expires_in(&self) -> Option<f64> {
        match output::property(&self.value, "expires_in") {
            Some(JsValue::Number(n)) => n.as_f64(),
            _ => None,
        }
    }

    /// `credentials.loginTime`, in seconds since the epoch: when gogdl got the token, and so when its `expires_in`
    /// began to run. `None` unless it is a finite number above 0.
    pub fn login_time(&self) -> Option<f64> {
        match output::property(&self.value, "loginTime") {
            Some(JsValue::Number(n)) => n
                .as_f64()
                .filter(|seconds| seconds.is_finite() && *seconds > 0.0),
            _ => None,
        }
    }

    /// The object as plain JSON, for a test that compares it with a recording. Never reachable from a shipped build.
    #[cfg(any(test, feature = "testing"))]
    pub fn to_value(&self) -> serde_json::Value {
        self.value.to_value()
    }
}

/// `CredentialsWithVerdict`: the credentials (when `gogdl auth` printed some) and what the run said about the session.
#[derive(Debug, Clone, PartialEq)]
pub struct CredentialsWithVerdict {
    pub credentials: Option<GogCredentials>,
    pub verdict: ProbeVerdict,
}

impl CredentialsWithVerdict {
    fn unknown() -> CredentialsWithVerdict {
        CredentialsWithVerdict {
            credentials: None,
            verdict: ProbeVerdict::Unknown,
        }
    }
}

/// The cached credentials and when they were fetched (`getFresh`, `put`, `clear` of the TS cache).
#[derive(Debug, Default)]
pub(crate) struct CredentialCache {
    credentials: Option<GogCredentials>,
    fetched_at: u64,
}

/// The one fetch in flight: its id (a later flight must not clear the slot of an earlier one) and the channel its answer
/// arrives on.
#[derive(Debug)]
pub(crate) struct Flight {
    id: u64,
    rx: watch::Receiver<Option<CredentialsWithVerdict>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn log(ctx: &GogCtx, prefix: Prefix, level: Level, message: &str) {
    ctx.launch.log_sink.general(prefix, level, message);
}

/// When a token fetched at `fetched_ms` ends, in milliseconds (the module's "TTL" paragraph).
fn end_of(credentials: &GogCredentials, fetched_ms: f64) -> Option<f64> {
    let lifetime = credentials.expires_in()? * 1000.0;
    let start = credentials
        .login_time()
        .map_or(fetched_ms, |seconds| (seconds * 1000.0).min(fetched_ms));
    Some(start + lifetime)
}

/// How long to wait before `gogdl auth` can renew the token a run that began at `began_ms` has just answered: `None` when
/// the token is good for longer than its last seconds. gogdl answers only a token alive when it looked, so one that ended
/// before the run began says the two clocks disagree, and asking again would not help.
fn renewal_wait(credentials: &GogCredentials, began_ms: u64, now_ms: u64) -> Option<Duration> {
    credentials.login_time()?;
    let now = now_ms as f64;
    let end = end_of(credentials, now)?;
    (end >= began_ms as f64 && end - now <= LAST_SECONDS_MS)
        .then(|| Duration::from_millis((end - now).max(0.0).ceil() as u64))
}

/// `getFresh()`: the cached credentials while inside their own stated lifetime (the module's "TTL" paragraph).
fn fresh_at(cache: &CredentialCache, now_ms: u64) -> Option<GogCredentials> {
    let credentials = cache.credentials.as_ref()?;
    let fetched = cache.fetched_at as f64;
    let end = end_of(credentials, fetched)?;
    let margin_point = end - EXPIRY_SAFETY_MARGIN_MS;
    let until = if fetched >= margin_point {
        end - LAST_SECONDS_MS
    } else {
        margin_point
    };
    ((now_ms as f64) < until).then(|| credentials.clone())
}

fn now_ms(ctx: &GogCtx) -> u64 {
    ctx.launch.engine.clock.now_ms()
}

/// Whether the cache holds credentials inside their lifetime right now.
pub fn is_fresh(ctx: &GogCtx) -> bool {
    fresh_at(&lock(&ctx.auth().cache), now_ms(ctx)).is_some()
}

/// The sign-in epoch: it moves when credentials are seeded by a login or cleared by a sign-out (D-22). It is the Rust
/// gog epoch, separate from the TypeScript `sessionEpoch.ts` one, which the TS pass still owns until 92.1.
pub fn epoch(ctx: &GogCtx) -> u64 {
    ctx.auth().epoch.load(Ordering::SeqCst)
}

/// `put`, fenced by the sign-in epoch (delta `gog-credentials-put-fenced-by-sign-in-epoch`, T-92-73): stores
/// `credentials` as fetched now only if the epoch is still the one the fetch began under. The TS `clear()` left the fetch
/// in flight and the fetch then stored its token, so a signed-out token was cached again (and a token a login had just
/// seeded was overwritten by an older one). The check and the write are one critical section with `clear` and
/// `seed_from_login`, which move the epoch under the same lock.
fn put_fenced(ctx: &GogCtx, credentials: GogCredentials, epoch_at_start: u64) {
    let mut cache = lock(&ctx.auth().cache);
    if ctx.auth().epoch.load(Ordering::SeqCst) != epoch_at_start {
        return;
    }
    cache.credentials = Some(credentials);
    cache.fetched_at = now_ms(ctx);
}

/// `GOGUser.logout`'s `gogRuntime.credentials.clear()`: drops the cache and moves the epoch. A fetch already in flight is
/// left alone, as in the TS, and ends without storing its token (it began under an older epoch).
pub fn clear(ctx: &GogCtx) {
    let mut cache = lock(&ctx.auth().cache);
    cache.credentials = None;
    cache.fetched_at = 0;
    ctx.auth().epoch.fetch_add(1, Ordering::SeqCst);
}

/// `JSON.parse` numbers print without a fraction when they are whole.
fn js_number(value: f64) -> Number {
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        Number::from(value as i64)
    } else {
        Number::from_f64(value).unwrap_or_else(|| Number::from(0))
    }
}

/// `loginDataToCredentials` (`gog/user.ts` 132-145): what `gogdl auth --code` answered, as the credentials the cache
/// stores, with the TS's own placeholders for the four fields no consumer reads, in the TS key order. It also moves the
/// epoch: a sign-in is the start of a new session.
pub fn seed_from_login(ctx: &GogCtx, data: &Credentials) {
    let mut entries: Vec<(String, JsValue)> = Vec::new();
    for key in ["access_token", "refresh_token", "user_id"] {
        if let Some(text) = data.text_field(key) {
            entries.push((key.to_string(), JsValue::String(text.to_string())));
        }
    }
    if let Some(expires_in) = data.number_field("expires_in") {
        entries.push((
            "expires_in".to_string(),
            JsValue::Number(js_number(expires_in)),
        ));
    }
    entries.push((
        "token_type".to_string(),
        JsValue::String("bearer".to_string()),
    ));
    entries.push(("scope".to_string(), JsValue::String(String::new())));
    entries.push(("session_id".to_string(), JsValue::String(String::new())));
    entries.push(("loginType".to_string(), JsValue::Number(Number::from(0))));
    let mut cache = lock(&ctx.auth().cache);
    cache.credentials = Some(GogCredentials {
        value: JsValue::Object(entries),
    });
    cache.fetched_at = now_ms(ctx);
    ctx.auth().epoch.fetch_add(1, Ordering::SeqCst);
}

/// `GOGUser.getCredentials`: the credentials, when there are any.
pub async fn get(ctx: &GogCtx, host: &RunnerHost) -> Option<GogCredentials> {
    get_with_verdict(ctx, host).await.credentials
}

/// What a caller finds when it asks for a fetch.
enum Joined {
    Fresh(GogCredentials),
    Wait(watch::Receiver<Option<CredentialsWithVerdict>>),
}

/// `getFresh()` then `singleFlight()`: the fresh cache, else the fetch in flight, else a fetch this call starts. The two
/// checks and the start are one critical section on the slot, so a fetch that has just put its answer is seen as fresh
/// and a second one is never started beside it (the fetch puts before it clears its slot).
fn join_or_start(ctx: &GogCtx, host: &RunnerHost) -> Joined {
    let auth = ctx.auth();
    let (id, epoch_at_start, tx, rx) = {
        let mut slot = lock(&auth.flight);
        if let Some(credentials) = fresh_at(&lock(&auth.cache), now_ms(ctx)) {
            return Joined::Fresh(credentials);
        }
        if let Some(flight) = slot.as_ref() {
            return Joined::Wait(flight.rx.clone());
        }
        let (tx, rx) = watch::channel(None);
        let id = auth.flights_started.fetch_add(1, Ordering::SeqCst) + 1;
        *slot = Some(Flight { id, rx: rx.clone() });
        // The epoch the fetch begins under, read with the slot taken: a `clear` or a sign-in after this fences it.
        (id, auth.epoch.load(Ordering::SeqCst), tx, rx)
    };
    tokio::spawn(fetch(ctx.clone(), host.clone(), id, epoch_at_start, tx));
    Joined::Wait(rx)
}

/// The answer of the flight a caller joined. A flight that ended without answering (it panicked) is `unknown`.
async fn wait(mut rx: watch::Receiver<Option<CredentialsWithVerdict>>) -> CredentialsWithVerdict {
    loop {
        let answered = rx.borrow_and_update().clone();
        if let Some(done) = answered {
            return done;
        }
        if rx.changed().await.is_err() {
            let last = rx.borrow().clone();
            return last.unwrap_or_else(CredentialsWithVerdict::unknown);
        }
    }
}

/// `GOGUser.getCredentialsWithVerdict`: the single `gogdl auth` site. The verdict is computed for every caller; only the
/// sign-in probe applies it. A cache hit is `healthy` (the cached token came from a successful fetch this session);
/// offline is `unknown` and spawns nothing.
pub async fn get_with_verdict(ctx: &GogCtx, host: &RunnerHost) -> CredentialsWithVerdict {
    if !ctx.launch.engine.is_online() {
        log(
            ctx,
            Prefix::Gog,
            Level::Warning,
            "Unable to get credentials - app is offline",
        );
        return CredentialsWithVerdict::unknown();
    }
    match join_or_start(ctx, host) {
        Joined::Fresh(credentials) => CredentialsWithVerdict {
            credentials: Some(credentials),
            verdict: ProbeVerdict::Healthy,
        },
        Joined::Wait(rx) => wait(rx).await,
    }
}

/// Clears the flight slot when the fetch ends, by any way (the answer sent, a panic), but only if the slot still holds
/// this flight (`if (inFlight === started) inFlight = null`).
struct SlotGuard {
    ctx: GogCtx,
    id: u64,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        let mut slot = lock(&self.ctx.auth().flight);
        if slot.as_ref().is_some_and(|flight| flight.id == self.id) {
            *slot = None;
        }
    }
}

/// The spawned fetch: holds the registrant for exactly its own length, and answers on `tx` before it clears the slot.
async fn fetch(
    ctx: GogCtx,
    host: RunnerHost,
    id: u64,
    epoch_at_start: u64,
    tx: watch::Sender<Option<CredentialsWithVerdict>>,
) {
    let _registrant = ctx.shutdown().register("gog-credentials");
    let _slot = SlotGuard {
        ctx: ctx.clone(),
        id,
    };
    let answer = fetch_past_the_last_seconds(&ctx, &host, epoch_at_start).await;
    let _ = tx.send(Some(answer));
}

/// `gogdl auth`, and once more when it answered a token in its last seconds (the module's "Last seconds" paragraph).
async fn fetch_past_the_last_seconds(
    ctx: &GogCtx,
    host: &RunnerHost,
    epoch_at_start: u64,
) -> CredentialsWithVerdict {
    let began = now_ms(ctx);
    let answer = spawn_credentials_with_verdict(ctx, host, epoch_at_start).await;
    let wait = answer
        .credentials
        .as_ref()
        .and_then(|credentials| renewal_wait(credentials, began, now_ms(ctx)));
    let Some(wait) = wait else {
        return answer;
    };
    let token = ctx.shutdown().token();
    tokio::select! {
        biased;
        _ = token.cancelled() => return answer,
        _ = tokio::time::sleep(wait) => {}
    }
    if epoch(ctx) != epoch_at_start {
        return answer;
    }
    spawn_credentials_with_verdict(ctx, host, epoch_at_start).await
}

/// `spawnCredentialsWithVerdict`: `gogdl auth` once, its output captured for the classifier and never logged.
async fn spawn_credentials_with_verdict(
    ctx: &GogCtx,
    host: &RunnerHost,
    epoch_at_start: u64,
) -> CredentialsWithVerdict {
    // Captured output, never `ExecResult.stderr`, and never logged: gogdl's stdout is a token-exchange object. The
    // runner masks it in its own log through the `GogAuth` sanitizer, which `run_gogdl` names for this command.
    let capture = Arc::new(Capture::default());
    let options = RunOptions {
        abort_id: Some(ABORT_ID.to_string()),
        observe: true,
        skip_error_handler: true,
        ..RunOptions::default()
    };
    let token = ctx.shutdown().token();
    let run = run_gogdl(ctx, &GogdlCommand::Auth, options, host, capture.clone());
    tokio::pin!(run);
    let ran = tokio::select! {
        done = &mut run => done,
        // The exit began: end the run by its abort id and wait for it to answer, which `run_gogdl` does promptly once
        // the child is gone (the runner also watches the shutdown token itself).
        _ = token.cancelled() => {
            let _ = ctx.runner().abort_run(&ctx.launch, ABORT_ID);
            (&mut run).await
        }
    };
    // A run that could not start (no binary, a refusal) left nothing to classify.
    let Ok(res) = ran else {
        return CredentialsWithVerdict::unknown();
    };
    let stdout = res.stdout;

    let credentials = match output::json_parse(&stdout) {
        Ok(value) if output::is_truthy(&value) => {
            let credentials = GogCredentials { value };
            put_fenced(ctx, credentials.clone(), epoch_at_start);
            Some(credentials)
        }
        // `null` (the stored session is gone) and the other falsy values are not credentials.
        Ok(_) => None,
        // The TS logged `String(error)` here, which V8 writes with the start of stdout in it. Only the length goes in
        // the log (T-92-72).
        Err(failure) => {
            log(
                ctx,
                Prefix::General,
                Level::Error,
                &format!(
                    "Error getting GOG credentials: stdoutLength: {}",
                    failure.utf16_len
                ),
            );
            None
        }
    };

    let (text, observed) = capture.take();
    let verdict = classify_gogdl_auth(GogdlAuthRun {
        stdout: &stdout,
        output: &text,
        observed,
        errored: res.error.is_some(),
        aborted: res.abort == Some(true),
        online: ctx.launch.engine.is_online(),
        auth_config_exists: ctx.paths.auth_json.exists(),
    });
    CredentialsWithVerdict {
        credentials,
        verdict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn creds(text: &str) -> GogCredentials {
        GogCredentials {
            value: output::json_parse(text).expect("json"),
        }
    }

    #[test]
    fn credentials_are_redacted_in_debug() {
        let c = creds(r#"{"access_token": "tok-PLANTED-2", "user_id": "u"}"#);
        assert_eq!(format!("{c:?}"), "<redacted>");
        assert_eq!(
            format!(
                "{:?}",
                CredentialsWithVerdict {
                    credentials: Some(c),
                    verdict: ProbeVerdict::Healthy
                }
            ),
            "CredentialsWithVerdict { credentials: Some(<redacted>), verdict: Healthy }"
        );
    }

    #[test]
    fn a_cache_is_fresh_to_one_minute_short_of_its_expiry() {
        let cache = CredentialCache {
            credentials: Some(creds(r#"{"access_token": "x", "expires_in": 3600}"#)),
            fetched_at: 1_000,
        };
        assert!(fresh_at(&cache, 1_000 + 3_539_999).is_some());
        assert!(fresh_at(&cache, 1_000 + 3_540_000).is_none());
    }

    #[test]
    fn a_missing_or_non_numeric_expiry_is_never_fresh() {
        for text in [
            r#"{"access_token": "x"}"#,
            r#"{"access_token": "x", "expires_in": "3600"}"#,
            r#"{"access_token": "x", "expires_in": null}"#,
        ] {
            let cache = CredentialCache {
                credentials: Some(creds(text)),
                fetched_at: 0,
            };
            assert!(fresh_at(&cache, 0).is_none(), "{text}");
        }
        assert!(fresh_at(&CredentialCache::default(), 0).is_none());
    }

    /// A token of 3600 s that began at `login_ms`, fetched at `fetched_at`.
    fn began_at(login_ms: u64, fetched_at: u64) -> CredentialCache {
        CredentialCache {
            credentials: Some(creds(&format!(
                r#"{{"access_token": "x", "expires_in": 3600, "loginTime": {}}}"#,
                login_ms as f64 / 1000.0
            ))),
            fetched_at,
        }
    }

    const LOGIN_MS: u64 = 1_000_000_000;
    const END_MS: u64 = LOGIN_MS + 3_600_000;

    #[test]
    fn the_lifetime_counts_from_the_login_time_not_the_fetch() {
        let cache = began_at(LOGIN_MS, LOGIN_MS + 600_000);
        assert!(fresh_at(&cache, LOGIN_MS + 3_539_999).is_some());
        assert!(fresh_at(&cache, LOGIN_MS + 3_540_000).is_none());
    }

    #[test]
    fn a_token_fetched_in_its_last_minute_is_kept_to_its_last_seconds() {
        for fetched_at in [END_MS - 60_000, END_MS - 10_000] {
            let cache = began_at(LOGIN_MS, fetched_at);
            assert!(fresh_at(&cache, fetched_at).is_some(), "{fetched_at}");
            assert!(fresh_at(&cache, END_MS - 5_001).is_some(), "{fetched_at}");
            assert!(fresh_at(&cache, END_MS - 5_000).is_none(), "{fetched_at}");
            assert!(fresh_at(&cache, END_MS + 300_000).is_none(), "{fetched_at}");
        }
    }

    #[test]
    fn only_a_token_in_its_last_seconds_is_waited_for() {
        let cache = began_at(LOGIN_MS, 0);
        let token = cache.credentials.as_ref().unwrap();
        let wait = |began, now| renewal_wait(token, began, now).map(|w| w.as_millis());
        assert_eq!(wait(END_MS - 7_001, END_MS - 5_001), None);
        assert_eq!(wait(END_MS - 7_000, END_MS - 5_000), Some(5_000));
        assert_eq!(wait(END_MS - 3_000, END_MS - 1_000), Some(1_000));
        // It ended while gogdl ran.
        assert_eq!(wait(END_MS - 1_000, END_MS + 1_000), Some(0));
        // It had ended before gogdl began, and gogdl still answered it.
        assert_eq!(wait(END_MS + 1, END_MS + 2_000), None);
        // No login time: its end is not known well enough to wait for.
        let token = creds(r#"{"access_token": "x", "expires_in": 3}"#);
        assert_eq!(renewal_wait(&token, 0, 0), None);
    }

    #[test]
    fn a_token_fetched_before_its_last_minute_is_stale_inside_it() {
        let cache = began_at(LOGIN_MS, END_MS - 60_001);
        assert!(fresh_at(&cache, END_MS - 30_000).is_none());
    }

    #[test]
    fn an_unusable_login_time_leaves_the_lifetime_counted_from_the_fetch() {
        let fetched_at = LOGIN_MS;
        // A login time the clock has not reached (the clock was set back), one that is no time at all (0 or below), none,
        // and two that are not numbers.
        for member in [
            r#", "loginTime": 2000000.5"#,
            r#", "loginTime": 0"#,
            r#", "loginTime": -1797012057.5"#,
            "",
            r#", "loginTime": "1000000""#,
            r#", "loginTime": null"#,
        ] {
            let cache = CredentialCache {
                credentials: Some(creds(&format!(
                    r#"{{"access_token": "x", "expires_in": 3600{member}}}"#
                ))),
                fetched_at,
            };
            assert!(
                fresh_at(&cache, fetched_at + 3_539_999).is_some(),
                "{member}"
            );
            assert!(
                fresh_at(&cache, fetched_at + 3_540_000).is_none(),
                "{member}"
            );
        }
    }

    #[test]
    fn a_login_time_does_not_make_a_token_with_no_expiry_fresh() {
        let cache = CredentialCache {
            credentials: Some(creds(r#"{"access_token": "x", "loginTime": 1000000}"#)),
            fetched_at: LOGIN_MS,
        };
        assert!(fresh_at(&cache, LOGIN_MS).is_none());
    }

    #[test]
    fn whole_numbers_print_without_a_fraction() {
        assert_eq!(js_number(3600.0).to_string(), "3600");
        assert_eq!(js_number(0.5).to_string(), "0.5");
    }

    #[test]
    fn the_fields_read_back_as_the_ts_reads_them() {
        let c = creds(r#"{"access_token": "a", "user_id": "u", "expires_in": 60}"#);
        assert_eq!(c.access_token(), Some("a"));
        assert_eq!(c.user_id(), Some("u"));
        assert_eq!(c.expires_in(), Some(60.0));
        let odd = creds(r#"{"access_token": 5, "user_id": null}"#);
        assert_eq!(odd.access_token(), None);
        assert_eq!(odd.user_id(), None);
    }
}
