//! Quick 261203-chw: the session policy SENDS verdicts about the "Steam sign-in expired" flag
//! (`credentialsMissing`) and never writes the flag itself. The owner, `applySignInVerdict` in the sidecar, sets
//! it, records and publishes; a write by the policy beside the verdict would make the owner's own verdict
//! `unchanged` (the flag is already set), which publishes nothing.
//!
//! The sink here records the changes and deliberately does NOT apply them to the document, so a write by the
//! policy itself shows in the document the test compares with its seed. (The goldens' `OwnerSink` applies them,
//! because there the document is compared with the one the TypeScript owner left.)
//!
//! Every check also asserts that the scripted CM saw exactly the calls the test scripted, and that the sink was
//! never blocked: on every change the sink asks the policy something that takes its state lock, from another
//! thread, and waits at most five seconds. A policy that sent a verdict while holding the lock would time out
//! here instead of hanging the run.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use common::*;
use gamelib_steamsvc::ports::{
    Clock, Outcome, PortFuture, SignInChange, SignInSink, TokenFailure, TokenNotice, TokenSource,
};
use gamelib_steamsvc::session::{AcquireRefusal, AcquireReply, SessionPolicy};
use gamelib_steamsvc::token::CachedToken;
use gamelib_steamsvc::trigger::AuthTriggerState;
use serde_json::{json, Value};

struct FixedClock;

impl Clock for FixedClock {
    fn now_ms(&self) -> u64 {
        BASE_MS
    }
}

/// The synthetic refresh token of the goldens.
const TOKEN: &str = "fake-refresh-token-0001";

/// A token source that counts its reads, answers a fixed value and can run one callback on the policy during
/// the first read, as a sign-in or a sign-out landing mid-read does.
struct CountingToken {
    answer: Option<String>,
    reads: AtomicUsize,
    during_read: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl CountingToken {
    fn new(answer: Option<&str>) -> CountingToken {
        CountingToken {
            answer: answer.map(str::to_string),
            reads: AtomicUsize::new(0),
            during_read: Mutex::new(None),
        }
    }
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
    fn on_read(&self, hook: impl FnOnce() + Send + 'static) {
        *self.during_read.lock().unwrap() = Some(Box::new(hook));
    }
}

impl TokenSource for CountingToken {
    fn read(&self, _trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>> {
        Box::pin(async move {
            self.reads.fetch_add(1, Ordering::SeqCst);
            let hook = self.during_read.lock().unwrap().take();
            if let Some(hook) = hook {
                hook();
            }
            Ok(self.answer.clone())
        })
    }
    fn write(&self, _token: String) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async { Ok(()) })
    }
    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async { Ok(()) })
    }
}

/// Records the changes, never applies them, and checks on each one that the policy's state lock is free.
#[derive(Default)]
struct ProbingSink {
    changes: Mutex<Vec<SignInChange>>,
    policy: OnceLock<Arc<SessionPolicy>>,
    blocked: AtomicUsize,
}

impl ProbingSink {
    fn changes(&self) -> Vec<SignInChange> {
        self.changes.lock().unwrap().clone()
    }
    fn blocked(&self) -> usize {
        self.blocked.load(Ordering::SeqCst)
    }
}

impl SignInSink for ProbingSink {
    fn changed(&self, change: SignInChange) {
        self.changes.lock().unwrap().push(change);
        if let Some(policy) = self.policy.get() {
            let policy = Arc::clone(policy);
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(policy.held_count());
            });
            if rx.recv_timeout(Duration::from_secs(5)).is_err() {
                self.blocked.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    fn token_notice(&self, _notice: TokenNotice) {}
}

struct Rig {
    policy: Arc<SessionPolicy>,
    cm: Arc<ScriptedCm>,
    config: Arc<RecordingConfig>,
    token: Arc<CountingToken>,
    sink: Arc<ProbingSink>,
    seed: Value,
}

fn signed_in_seed() -> Value {
    json!({
        "isLoggedIn": true,
        "__internal__": { "gamelib": { "schemaVersion": 1 } },
        "userData": { "username": "synthetic-user", "steamId": "76561190000000001" }
    })
}

/// A policy over `seed`, a token slot that answers `slot`, and a CM that must see exactly `calls`.
fn rig(seed: Value, slot: Option<&str>, calls: Vec<Value>) -> Rig {
    let cm = Arc::new(ScriptedCm::new(calls));
    let config = Arc::new(RecordingConfig::seeded(Some(&seed)));
    let token = Arc::new(CountingToken::new(slot));
    let sink = Arc::new(ProbingSink::default());
    let policy = Arc::new(SessionPolicy::new(
        cm.clone(),
        config.clone(),
        Arc::new(CachedToken::new(token.clone(), Arc::new(FixedClock))),
        Arc::new(AuthTriggerState::new()),
        sink.clone(),
    ));
    sink.policy.set(policy.clone()).ok().expect("set once");
    Rig {
        policy,
        cm,
        config,
        token,
        sink,
        seed,
    }
}

impl Rig {
    /// The end of every check: the CM saw what was scripted, the sink was never blocked, and the document is the
    /// seed (the policy wrote nothing).
    fn finish(&self, what: &str) {
        self.cm
            .finish()
            .unwrap_or_else(|left| panic!("{what}: the CM calls were not as scripted: {left:?}"));
        assert_eq!(
            self.sink.blocked(),
            0,
            "{what}: the policy's state lock was held while the owner took a verdict"
        );
        assert_eq!(
            self.config.document(),
            Some(self.seed.clone()),
            "{what}: the policy wrote to the config document itself"
        );
    }
}

/// The two CM calls of the connection check, both answering connected.
fn connected_calls() -> Vec<Value> {
    vec![
        json!({ "channel": "steamcm_session_status", "args": [], "leg": "main", "reply": { "connected": true } }),
        json!({ "channel": "steamcm_session_ensure_connected", "args": [], "leg": "main", "reply": { "connected": true } }),
    ]
}

/// The acquire the policy makes with the stored token, and the CM's answer to it.
fn acquire_call(reply: Value) -> Value {
    json!({
        "channel": "steamcm_session_acquire",
        "args": [{ "refreshToken": TOKEN, "reason": "user-install", "logonId": 0 }],
        "leg": "main",
        "reply": reply
    })
}

#[tokio::test(start_paused = true)]
async fn an_absent_token_sends_one_expired_verdict_and_writes_nothing_itself() {
    let r = rig(signed_in_seed(), None, Vec::new());
    assert_eq!(
        r.policy.acquire("user-install").await,
        AcquireReply::Refused(AcquireRefusal::TokenAbsent)
    );
    assert_eq!(
        r.sink.changes(),
        vec![SignInChange::Verdict(Outcome::Expired)]
    );
    assert_eq!(r.token.reads(), 1);
    r.finish("an absent token");
}

/// Where a sign-in or a sign-out lands while the call is in flight.
#[derive(Clone, Copy, Debug)]
enum Overtaken {
    SignIn,
    SignOut,
}

fn overtake(policy: &Arc<SessionPolicy>, how: Overtaken) -> impl FnOnce() + Send + 'static {
    let policy = Arc::clone(policy);
    move || match how {
        Overtaken::SignIn => policy.note_signed_in(),
        Overtaken::SignOut => policy.sign_out_fence(),
    }
}

#[tokio::test(start_paused = true)]
async fn a_verdict_that_a_sign_in_or_a_sign_out_overtook_is_not_sent() {
    for how in [Overtaken::SignIn, Overtaken::SignOut] {
        let at = format!("{how:?} during the token read");
        let r = rig(signed_in_seed(), None, Vec::new());
        r.token.on_read(overtake(&r.policy, how));
        let reply = r.policy.acquire("user-install").await;
        assert!(!reply.is_ok(), "{at}: {reply:?}");
        assert_eq!(
            r.sink.changes(),
            Vec::new(),
            "{at}: a stale verdict was sent"
        );
        r.finish(&at);
    }

    // The connection check: the move lands while either CM call is in flight. Its seed holds the flag, so a
    // delete by the policy would show in the document too.
    for channel in ["steamcm_session_status", "steamcm_session_ensure_connected"] {
        for how in [Overtaken::SignIn, Overtaken::SignOut] {
            let at = format!("{how:?} during {channel}");
            let mut seed = signed_in_seed();
            seed["credentialsMissing"] = json!(true);
            let r = rig(seed, Some(TOKEN), connected_calls());
            r.cm.before_reply(channel, overtake(&r.policy, how));
            assert!(r.policy.ensure_connected().await, "{at}");
            assert_eq!(
                r.sink.changes(),
                Vec::new(),
                "{at}: a stale verdict was sent"
            );
            assert_eq!(r.token.reads(), 0, "{at}");
            r.finish(&at);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn an_acquire_that_starts_while_a_sign_out_runs_reads_no_token_and_judges_nothing() {
    // The sign-out moves the epoch first and deletes `isLoggedIn` last: in between, the document still says
    // signed in. Both an empty slot and a stored token must be refused as signed out.
    for slot in [None, Some(TOKEN)] {
        let at = format!("slot {}", if slot.is_some() { "stored" } else { "empty" });
        let r = rig(signed_in_seed(), slot, Vec::new());
        r.policy.sign_out_fence();
        assert_eq!(
            r.policy.acquire("user-install").await,
            AcquireReply::Refused(AcquireRefusal::NotSignedIn),
            "{at}"
        );
        assert_eq!(r.token.reads(), 0, "{at}: the token was read");
        assert_eq!(r.sink.changes(), Vec::new(), "{at}: a verdict was sent");
        r.finish(&at);
    }

    // The next sign-in ends it: an empty slot is `token-absent` again, with one verdict.
    let r = rig(signed_in_seed(), None, Vec::new());
    r.policy.sign_out_fence();
    r.policy.note_signed_in();
    assert_eq!(
        r.policy.acquire("user-install").await,
        AcquireReply::Refused(AcquireRefusal::TokenAbsent)
    );
    assert_eq!(
        r.sink.changes(),
        vec![SignInChange::Verdict(Outcome::Expired)]
    );
    r.finish("after the next sign-in");
}

#[tokio::test(start_paused = true)]
async fn an_open_session_sends_one_healthy_verdict_and_deletes_nothing_itself() {
    let mut seed = signed_in_seed();
    seed["credentialsMissing"] = json!(true);
    let r = rig(seed, Some(TOKEN), connected_calls());
    assert!(r.policy.ensure_connected().await);
    assert_eq!(
        r.sink.changes(),
        vec![SignInChange::Verdict(Outcome::Healthy)]
    );
    assert_eq!(r.token.reads(), 0, "an open session reads no token");
    r.finish("an open session");
}

#[tokio::test(start_paused = true)]
async fn a_refused_logon_without_a_detail_is_remembered_as_unknown_and_judged_as_nothing() {
    let refused = json!({ "ok": false, "refusal": "logon-rejected" });
    let rows: Vec<(&str, Value)> = vec![
        ("no logonFailure member", refused),
        (
            "a null logonFailure",
            json!({ "ok": false, "refusal": "logon-rejected", "logonFailure": null }),
        ),
        (
            "a text instead of an object",
            json!({ "ok": false, "refusal": "logon-rejected", "logonFailure": "AccessDenied" }),
        ),
        // The control: an empty object is a detail with no kind, remembered as unknown already.
        (
            "an empty object",
            json!({ "ok": false, "refusal": "logon-rejected", "logonFailure": {} }),
        ),
    ];
    for (at, reply) in rows {
        let r = rig(signed_in_seed(), Some(TOKEN), vec![acquire_call(reply)]);
        assert_eq!(
            r.policy.acquire("user-install").await,
            AcquireReply::Refused(AcquireRefusal::LogonRejected),
            "{at}"
        );
        let failure = r.policy.logon_failure();
        assert_eq!(
            failure.as_ref().map(|f| (f.message.as_str(), f.eresult)),
            Some(("unknown", None)),
            "{at}: the kept failure"
        );
        assert_eq!(r.sink.changes(), Vec::new(), "{at}: a verdict was sent");
        r.finish(at);
    }
}
