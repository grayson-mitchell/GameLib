//! The Humble login watch (D-03, D-21): `watchForLogin`, `startLogin`, `reconnect`, `stopLogin` and the
//! navigation relay, over the [`LoginWindow`] seam the shell implements with its Rust-owned login windows.
//!
//! One watch runs at a time. It opens the Ory sign-in page with the plain Chrome user agent (the
//! engine's own `Electron/x` token makes SSO providers restrict the sign-in), then polls the window's
//! jar every [`COOKIE_POLL_INTERVAL`]:
//!
//! - it reads through `cookies` with the page host, which matches an apex-domain cookie for a `www.` host
//!   (the per-URL cookie read drops exactly that cookie on macOS), and never through a script-side cookie read;
//! - zero cookies is "not signed in yet" only after the jar has proven live once: from a jar never proven
//!   live it is a dead cookie API, and the watch ends with `Error` rather than polling on it;
//! - a candidate is `ory_session_*` (stored as the full `name=value`) or the legacy `_simpleauth_sess`;
//!   it is only a CANDIDATE, because Humble hands a session cookie to anonymous visitors too, so
//!   `session-status` must say `authenticated` before anything is stored. A rejected value is throttled
//!   for [`VALIDATION_THROTTLE`] on the poll path and re-checked at once on a forced revalidation (a
//!   finished navigation, or the renderer's navigation relay), never blacklisted;
//! - the deadline is [`LOGIN_WATCH_TIMEOUT`], re-armed by every finished navigation, so an actively
//!   navigating user is never cut off and an orphaned watch never polls for ever. Reaching it is a silent
//!   cancel: `Waiting`, nothing stored.
//!
//! The watch is its own task, holding a `humble-login` shutdown registrant: it ends and closes its
//! window when the application exits, and an op future that is dropped does not strand the window. It
//! closes its window exactly once on every exit path, and a window whose `open` resolves after the watch
//! ended is closed on arrival.
//!
//! The commit is not cancellable: once `session-status` says `authenticated` and no stop has landed, the
//! secret, the flags, the epoch bump and the push are written together.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::{watch, Notify};
use tokio::time::{interval_at, sleep_until, Instant, MissedTickBehavior};

use super::sign_in::{note_signed_in, AUTH_STATE_CHANNEL};
use super::{classify_cookie_read, CookieReadVerdict, HUMBLE_COOKIE_HOST, HUMBLE_LOGIN_URL};
use crate::adapter::session::{session_status_of, SessionStatus, ORY_SESSION_COOKIE_PREFIX};
use crate::ctx::{HumbleCtx, LoginCookie, LoginFuture, LoginWindow, NavEvent};
use crate::secrets::HumbleSlot;
use crate::stores::{set_config_flag, ConfigFlag};

/// The backstop cookie poll (a navigation does not always fire an event the poll can rely on).
pub const COOKIE_POLL_INTERVAL: Duration = Duration::from_millis(1500);

/// A candidate value that was just rejected is not re-validated by the poll more often than this.
pub const VALIDATION_THROTTLE: Duration = Duration::from_millis(3000);

/// The hard deadline of one watch, re-armed on every finished navigation.
pub const LOGIN_WATCH_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// How often an unchanged rejection or an unchanged "no candidate" is logged again.
const LIVENESS_LOG_INTERVAL: Duration = Duration::from_secs(30);

/// How long closing a window may take before the watch gives up waiting for it.
const CLOSE_BOUND: Duration = Duration::from_secs(3);

/// How a watch ended (`LoginResult.status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginOutcome {
    /// A session was validated and stored.
    Done,
    /// A silent cancel (a stop, the deadline, a shutdown): nothing was stored.
    Waiting,
    /// The watch could not continue (the window did not open, the jar cannot be read).
    Error,
    /// The user closed the sign-in window: the deliberate way to back out, never a failure.
    Cancelled,
    /// Humble answered the sign-in page with a refusal (403): the window closes and the user is told.
    Refused,
}

impl LoginOutcome {
    pub fn word(self) -> &'static str {
        match self {
            LoginOutcome::Done => "done",
            LoginOutcome::Waiting => "waiting",
            LoginOutcome::Error => "error",
            LoginOutcome::Cancelled => "cancelled",
            LoginOutcome::Refused => "refused",
        }
    }

    /// `{ status }`. The tile shows a generic "Connected": no username rides with a sign-in.
    pub fn to_value(self) -> Value {
        json!({ "status": self.word() })
    }
}

/// The one watch that is running, as the stop and navigation ops reach it.
struct ActiveWatch {
    id: u64,
    stopped: Arc<AtomicBool>,
    stop: Arc<Notify>,
    nav: Arc<Notify>,
    /// `true` once the watch's task has ended (its window closed).
    done: watch::Receiver<bool>,
}

/// The slot holding the running watch (shared by every clone of the context).
#[derive(Default)]
pub struct WatchSlot {
    active: Mutex<Option<ActiveWatch>>,
    next_id: AtomicU64,
}

impl WatchSlot {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<ActiveWatch>> {
        self.active.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether a watch is running.
    pub fn is_running(&self) -> bool {
        self.lock().is_some()
    }

    /// Installs `new` and hands back the watch it replaces.
    fn replace(&self, new: ActiveWatch) -> Option<ActiveWatch> {
        self.lock().replace(new)
    }

    fn clear_if(&self, id: u64) {
        let mut slot = self.lock();
        if slot.as_ref().is_some_and(|w| w.id == id) {
            *slot = None;
        }
    }

    /// `stopLogin`: a silent cancel of the running watch. Nothing is running: nothing happens.
    pub fn stop(&self) {
        if let Some(watch) = self.lock().as_ref() {
            watch.stopped.store(true, Ordering::SeqCst);
            watch.stop.notify_one();
        }
    }

    /// `notifyLoginNavigated`: the renderer saw the login page navigate. Re-arms the deadline and forces a
    /// re-validation that bypasses the throttle.
    pub fn navigated(&self) {
        if let Some(watch) = self.lock().as_ref() {
            watch.nav.notify_one();
        }
    }
}

/// `startLogin`: the login watch over the Ory sign-in page.
pub async fn start_login(ctx: &HumbleCtx) -> LoginOutcome {
    watch_for_login(ctx).await
}

/// `reconnect`: the same watch (the cookie jar and the user state are kept).
pub async fn reconnect(ctx: &HumbleCtx) -> LoginOutcome {
    watch_for_login(ctx).await
}

/// `stopLogin`.
pub fn stop_login(ctx: &HumbleCtx) {
    ctx.login_watch.stop();
}

/// `notifyLoginNavigated`.
pub fn notify_login_navigated(ctx: &HumbleCtx) {
    ctx.login_watch.navigated();
}

async fn watch_for_login(ctx: &HumbleCtx) -> LoginOutcome {
    let Some(window) = ctx.login.clone() else {
        ctx.warn("Humble login: no login window is wired");
        return LoginOutcome::Error;
    };
    if ctx.shutdown.token().is_cancelled() {
        return LoginOutcome::Waiting;
    }
    let registrant = ctx.shutdown.register("humble-login");

    let (done_tx, done_rx) = watch::channel(false);
    let control = Control {
        id: ctx.login_watch.next_id.fetch_add(1, Ordering::SeqCst),
        stopped: Arc::new(AtomicBool::new(false)),
        stop: Arc::new(Notify::new()),
        nav: Arc::new(Notify::new()),
    };
    // A second start tears the first watch down: it settles `Waiting` and closes its window before this
    // one opens its own.
    let previous = ctx.login_watch.replace(ActiveWatch {
        id: control.id,
        stopped: Arc::clone(&control.stopped),
        stop: Arc::clone(&control.stop),
        nav: Arc::clone(&control.nav),
        done: done_rx,
    });
    let previous_done = previous.map(|previous| {
        previous.stopped.store(true, Ordering::SeqCst);
        previous.stop.notify_one();
        previous.done
    });

    let task_ctx = ctx.clone();
    let task = tokio::spawn(async move {
        if let Some(mut done) = previous_done {
            while !*done.borrow() {
                if done.changed().await.is_err() {
                    break;
                }
            }
        }
        let id = control.id;
        let outcome = run(&task_ctx, window, control).await;
        task_ctx.login_watch.clear_if(id);
        let _ = done_tx.send(true);
        drop(registrant);
        outcome
    });
    task.await.unwrap_or(LoginOutcome::Error)
}

/// What stops the watch from outside, handed to its task.
struct Control {
    id: u64,
    stopped: Arc<AtomicBool>,
    stop: Arc<Notify>,
    nav: Arc<Notify>,
}

/// Waits for the pending open; never ready once it has resolved.
async fn open_resolved(open: &mut Option<LoginFuture<String>>) -> Result<String, ()> {
    match open {
        Some(pending) => {
            let result = pending.await.map_err(|_| ());
            *open = None;
            result
        }
        None => std::future::pending().await,
    }
}

/// A step ends the watch.
struct Finish(LoginOutcome);

struct Watch {
    ctx: HumbleCtx,
    window: Arc<dyn LoginWindow>,
    control: Control,
    deadline: Instant,
    label: Option<String>,
    ever_proved_live: bool,
    last_rejected: Option<(String, Instant)>,
    rejection_log: RejectionLog,
    not_found_log: NotFoundLog,
}

impl Watch {
    fn arm_deadline(&mut self) {
        self.deadline = Instant::now() + LOGIN_WATCH_TIMEOUT;
    }

    /// Whether the watch has been told to end, or its deadline has passed: what the TypeScript's `settled`
    /// said at an `await` boundary.
    fn interrupted(&self) -> bool {
        self.ctx.shutdown.token().is_cancelled()
            || self.control.stopped.load(Ordering::SeqCst)
            || Instant::now() >= self.deadline
    }

    /// Races one seam call against the stop, the shutdown and the deadline. The call has been made
    /// either way (the window records it when it is called): only its answer is dropped.
    async fn guard<T>(&self, call: LoginFuture<T>) -> Result<Result<T, ()>, Finish> {
        let token = self.ctx.shutdown.token();
        tokio::select! {
            biased;
            _ = token.cancelled() => Err(Finish(LoginOutcome::Waiting)),
            _ = self.control.stop.notified() => Err(Finish(LoginOutcome::Waiting)),
            _ = sleep_until(self.deadline) => Err(Finish(LoginOutcome::Waiting)),
            answer = call => Ok(answer.map_err(|_| ())),
        }
    }

    async fn guard_future<T>(
        &self,
        call: impl std::future::Future<Output = T>,
    ) -> Result<T, Finish> {
        let token = self.ctx.shutdown.token();
        tokio::select! {
            biased;
            _ = token.cancelled() => Err(Finish(LoginOutcome::Waiting)),
            _ = self.control.stop.notified() => Err(Finish(LoginOutcome::Waiting)),
            _ = sleep_until(self.deadline) => Err(Finish(LoginOutcome::Waiting)),
            answer = call => Ok(answer),
        }
    }

    fn check_interrupt(&self) -> Result<(), Finish> {
        if self.interrupted() {
            Err(Finish(LoginOutcome::Waiting))
        } else {
            Ok(())
        }
    }

    /// One poll: the TypeScript's `checkCookie`. `Ok` keeps watching.
    async fn step(&mut self, force: bool) -> Result<(), Finish> {
        let mut force = force;
        // The window is not open yet.
        let Some(label) = self.label.clone() else {
            return Ok(());
        };

        // Drain the main-frame navigation events BEFORE the jar read (never a sub-frame one: a
        // third-party ad iframe must not re-arm the deadline).
        match self.guard(self.window.take_events(label.clone())).await? {
            Ok(events) => {
                if events.contains(&NavEvent::Closed) {
                    self.ctx.info(
                        "Humble login window closed before login completed - cancelling watch",
                    );
                    return Err(Finish(LoginOutcome::Cancelled));
                }
                if events.contains(&NavEvent::Refused) {
                    self.ctx
                        .warn("Humble login page was refused by Humble - ending watch");
                    return Err(Finish(LoginOutcome::Refused));
                }
                if events.contains(&NavEvent::Finished) {
                    self.arm_deadline();
                    force = true;
                }
            }
            Err(()) => self
                .ctx
                .warn("Humble login nav-event drain failed (non-fatal)"),
        }
        self.check_interrupt()?;

        let read = self
            .guard(
                self.window
                    .cookies(label.clone(), HUMBLE_COOKIE_HOST.to_string(), Vec::new()),
            )
            .await?;
        self.check_interrupt()?;
        let (total, matched) = match read {
            Ok(read) => (Some(read.total), read.matched),
            Err(()) => {
                self.ctx.warn("Humble login-window cookie read failed");
                (None, Vec::new())
            }
        };
        if total.is_some_and(|t| t > 0) {
            self.ever_proved_live = true;
        }
        match classify_cookie_read(total, self.ever_proved_live) {
            CookieReadVerdict::Undecidable => {
                // Never keep polling on this verdict: an empty jar and a dead cookie API look the same.
                self.ctx.warn(
                    "Humble login-window cookie read UNDECIDABLE - aborting watch loudly (never poll on this verdict)",
                );
                return Err(Finish(LoginOutcome::Error));
            }
            CookieReadVerdict::UnsupportedOrError => {
                self.ctx
                    .warn("Humble login-window cookie read UNSUPPORTED_OR_ERROR - aborting watch");
                return Err(Finish(LoginOutcome::Error));
            }
            CookieReadVerdict::SupportedButEmpty => return Ok(()),
            CookieReadVerdict::SupportedNonEmpty => {}
        }

        let Some(candidate) = candidate_of(&matched) else {
            self.not_found_log
                .note(&self.ctx, total.unwrap_or(0), matched.len());
            return Ok(());
        };
        // The cookie values are done with: nothing below keeps the jar read.
        drop(matched);

        // The poll-path throttle only: a forced revalidation bypasses it.
        if !force {
            if let Some((value, at)) = &self.last_rejected {
                if *value == candidate && at.elapsed() < VALIDATION_THROTTLE {
                    return Ok(());
                }
            }
        }

        // Validate BEFORE storing anything: a cookie is only a candidate until session-status accepts it.
        let status = match self
            .guard_future(session_status_of(&self.ctx, &candidate))
            .await?
        {
            Ok(status) => status,
            Err(_) => {
                // A failed request is transient: no rejection is recorded, the next tick retries.
                self.ctx.warn("Humble login validation during login failed");
                return Ok(());
            }
        };
        // A stop that landed while the request was in flight: nothing is stored.
        self.check_interrupt()?;
        if status != SessionStatus::Authenticated {
            // The normal state of an Ory AAL1 session after the first factor: store nothing and keep
            // watching until the second factor completes.
            self.rejection_log.note(&self.ctx, status_word(status));
            self.last_rejected = Some((candidate, Instant::now()));
            return Ok(());
        }

        if self.commit(&candidate, &label).await {
            Err(Finish(LoginOutcome::Done))
        } else {
            Ok(())
        }
    }

    /// Stores the validated session. Not cancellable: the secret, the flags, the epoch, the CSRF token and
    /// the push are written as one. `false` when a flag could not be written (the watch keeps going and
    /// retries, as a thrown store write did in the TypeScript).
    async fn commit(&mut self, candidate: &str, label: &str) -> bool {
        let ctx = &self.ctx;
        ctx.secrets.store(ctx, HumbleSlot::Session, candidate).await;
        if set_config_flag(ctx, ConfigFlag::IsLoggedIn, true).is_err()
            || set_config_flag(ctx, ConfigFlag::Expired, false).is_err()
        {
            ctx.warn("Humble login cookie check failed: the account state could not be written");
            return false;
        }
        // A completed sign-in outranks any probe that began earlier.
        note_signed_in(ctx);

        // The csrf_cookie, read from the SAME window whose candidate was just accepted. Absence is not
        // fatal: nothing is stored for it and the sign-in stands.
        match self
            .window
            .cookies(
                label.to_string(),
                HUMBLE_COOKIE_HOST.to_string(),
                vec!["csrf_cookie".to_string()],
            )
            .await
        {
            Ok(read) => {
                let csrf = read
                    .matched
                    .into_iter()
                    .find(|c| c.name == "csrf_cookie" && !c.value.is_empty());
                if let Some(cookie) = csrf {
                    ctx.secrets
                        .store(ctx, HumbleSlot::Csrf, &cookie.value)
                        .await;
                }
            }
            Err(_) => ctx.warn("Humble csrf_cookie capture failed (non-fatal, optional)"),
        }

        // The authoritative state, so the renderer converges even if the sign-in route unmounted before
        // this watch's result arrived. Cookie-free by construction.
        ctx.emitter.emit(
            AUTH_STATE_CHANNEL,
            vec![super::sign_in::auth_state_value(None, false)],
        );
        true
    }
}

/// A login candidate: `ory_session_*` as the full `name=value` pair, else the legacy `_simpleauth_sess`
/// as its bare value. The ory cookie wins when both are present.
fn candidate_of(matched: &[LoginCookie]) -> Option<String> {
    let ory = matched
        .iter()
        .find(|c| c.name.starts_with(ORY_SESSION_COOKIE_PREFIX));
    let legacy = matched.iter().find(|c| c.name == "_simpleauth_sess");
    match (ory, legacy) {
        (Some(c), _) => Some(format!("{}={}", c.name, c.value)),
        (None, Some(c)) => Some(c.value.clone()),
        (None, None) => None,
    }
}

fn status_word(status: SessionStatus) -> &'static str {
    match status {
        SessionStatus::Authenticated => "authenticated",
        SessionStatus::Anonymous => "anonymous",
        SessionStatus::Unknown => "unknown",
        SessionStatus::Expired => "expired",
    }
}

/// `logRejectionStatus`: identical consecutive rejections collapse to one line, a change of status logs
/// at once, and a low-frequency heartbeat during a long unchanged wait reports how many were suppressed,
/// so "too noisy" can never become "silently wedged".
#[derive(Default)]
struct RejectionLog {
    last_status: Option<&'static str>,
    suppressed: u32,
    last_at: Option<Instant>,
}

impl RejectionLog {
    fn note(&mut self, ctx: &HumbleCtx, status: &'static str) {
        let now = Instant::now();
        if self.last_status != Some(status) {
            ctx.warn(&if self.suppressed > 0 {
                format!(
                    "Humble login validation rejected candidate session (status changed; {} prior identical rejection(s) suppressed): {status}",
                    self.suppressed
                )
            } else {
                format!("Humble login validation rejected candidate session: {status}")
            });
            self.last_status = Some(status);
            self.suppressed = 0;
            self.last_at = Some(now);
            return;
        }
        if self
            .last_at
            .map_or(true, |at| now.duration_since(at) >= LIVENESS_LOG_INTERVAL)
        {
            ctx.warn(&format!(
                "Humble login still waiting (status unchanged; {} rejection(s) suppressed since the last line): {status}",
                self.suppressed
            ));
            self.suppressed = 0;
            self.last_at = Some(now);
            return;
        }
        self.suppressed += 1;
    }
}

/// `logCandidateNotFoundStatus`: the jar is live but holds no session cookie. The first tick logs, then
/// one line per [`LIVENESS_LOG_INTERVAL`] with the suppressed count. Counts only: never a cookie name.
#[derive(Default)]
struct NotFoundLog {
    last_at: Option<Instant>,
    suppressed: u32,
}

impl NotFoundLog {
    fn note(&mut self, ctx: &HumbleCtx, total: u64, matched: usize) {
        let now = Instant::now();
        if self
            .last_at
            .map_or(true, |at| now.duration_since(at) >= LIVENESS_LOG_INTERVAL)
        {
            ctx.warn(&if self.suppressed > 0 {
                format!(
                    "Humble login-window cookie jar is live but no Humble session cookie was found in the filtered set (status unchanged; {} prior identical tick(s) suppressed): total={total} matchedCount={matched}",
                    self.suppressed
                )
            } else {
                format!(
                    "Humble login-window cookie jar is live but no Humble session cookie was found in the filtered set: total={total} matchedCount={matched}"
                )
            });
            self.last_at = Some(now);
            self.suppressed = 0;
            return;
        }
        self.suppressed += 1;
    }
}

/// The watch's own task: opens the window, polls, ends, closes.
async fn run(ctx: &HumbleCtx, window: Arc<dyn LoginWindow>, control: Control) -> LoginOutcome {
    let token = ctx.shutdown.token();
    let started = Instant::now();
    let mut watch = Watch {
        ctx: ctx.clone(),
        window: Arc::clone(&window),
        deadline: started + LOGIN_WATCH_TIMEOUT,
        control,
        label: None,
        ever_proved_live: false,
        last_rejected: None,
        rejection_log: RejectionLog::default(),
        not_found_log: NotFoundLog::default(),
    };
    // The window opens with the standard Chrome user agent, and stays open for the whole poll: closing it
    // destroys the cookie handle. It is closed exactly once, below.
    let mut open: Option<LoginFuture<String>> =
        Some(window.open(HUMBLE_LOGIN_URL.to_string(), true, ctx.login_user_agent()));
    let mut ticks = interval_at(started + COOKIE_POLL_INTERVAL, COOKIE_POLL_INTERVAL);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);

    let outcome = loop {
        let stop = Arc::clone(&watch.control.stop);
        let nav = Arc::clone(&watch.control.nav);
        let next = tokio::select! {
            biased;
            _ = token.cancelled() => Some(LoginOutcome::Waiting),
            _ = stop.notified() => Some(LoginOutcome::Waiting),
            opened = open_resolved(&mut open) => match opened {
                Ok(label) => {
                    watch.label = Some(label);
                    None
                }
                Err(()) => {
                    ctx.warn("Humble login window open failed");
                    Some(LoginOutcome::Error)
                }
            },
            _ = ticks.tick() => step_outcome(watch.step(false).await),
            _ = sleep_until(watch.deadline) => Some(LoginOutcome::Waiting),
            _ = nav.notified() => {
                // A navigation relay proves the user is still signing in: re-arm the deadline.
                watch.arm_deadline();
                step_outcome(watch.step(true).await)
            }
        };
        if let Some(outcome) = next {
            break outcome;
        }
    };

    // The window closes exactly once, on every exit path.
    match watch.label.take() {
        Some(label) => close_window(ctx, &window, label).await,
        None => {
            if let Some(pending) = open.take() {
                close_when_open_resolves(ctx, Arc::clone(&window), pending);
            }
        }
    }
    outcome
}

fn step_outcome(step: Result<(), Finish>) -> Option<LoginOutcome> {
    match step {
        Ok(()) => None,
        Err(Finish(outcome)) => Some(outcome),
    }
}

async fn close_window(ctx: &HumbleCtx, window: &Arc<dyn LoginWindow>, label: String) {
    match tokio::time::timeout(CLOSE_BOUND, window.close(label)).await {
        Ok(Ok(_)) => {}
        Ok(Err(_)) | Err(_) => ctx.warn("Humble login window close failed (non-fatal)"),
    }
}

/// The watch ended before its window opened: whenever the open resolves, the window it made is closed on
/// arrival, so a stop never leaks one. Holds a registrant while it waits and gives up at shutdown.
fn close_when_open_resolves(
    ctx: &HumbleCtx,
    window: Arc<dyn LoginWindow>,
    pending: LoginFuture<String>,
) {
    let registrant = ctx.shutdown.register("humble-login");
    let token = ctx.shutdown.token();
    let ctx = ctx.clone();
    tokio::spawn(async move {
        tokio::select! {
            biased;
            _ = token.cancelled() => {}
            opened = pending => {
                if let Ok(label) = opened {
                    close_window(&ctx, &window, label).await;
                }
            }
        }
        drop(registrant);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie(name: &str, value: &str) -> LoginCookie {
        LoginCookie {
            name: name.to_string(),
            domain: Some(".humblebundle.com".to_string()),
            value: value.to_string(),
        }
    }

    #[test]
    fn the_ory_cookie_is_a_name_value_pair_and_wins_over_the_legacy_one() {
        let jar = [
            cookie("fake_tracking", "t"),
            cookie("_simpleauth_sess", "legacy"),
            cookie("ory_session_abc", "v"),
        ];
        assert_eq!(candidate_of(&jar).as_deref(), Some("ory_session_abc=v"));
    }

    #[test]
    fn the_legacy_cookie_is_the_bare_value_and_no_cookie_is_no_candidate() {
        assert_eq!(
            candidate_of(&[cookie("_simpleauth_sess", "legacy")]).as_deref(),
            Some("legacy")
        );
        assert_eq!(candidate_of(&[cookie("fake_tracking", "t")]), None);
        assert_eq!(candidate_of(&[]), None);
    }

    #[test]
    fn an_outcome_is_the_status_word_the_renderer_reads() {
        assert_eq!(LoginOutcome::Done.to_value(), json!({ "status": "done" }));
        assert_eq!(LoginOutcome::Cancelled.word(), "cancelled");
    }

    #[test]
    fn the_constants_are_the_typescripts() {
        assert_eq!(COOKIE_POLL_INTERVAL, Duration::from_millis(1500));
        assert_eq!(VALIDATION_THROTTLE, Duration::from_millis(3000));
        assert_eq!(LOGIN_WATCH_TIMEOUT, Duration::from_secs(600));
    }
}
