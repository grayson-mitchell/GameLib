//! The configure gate (90-08, SC2, review 79 C2/WR-04): one shared, bounded configure attempt per burst of callers,
//! success remembered, failure forgotten so the next session operation retries it. Time is paused, so the 10 s
//! bound is exact and a hung configure costs no wall clock.

mod common;

use std::sync::Arc;

use common::*;
use gamelib_steamsvc::configure::{needs_configure, ConfigureGate, CONFIGURE_BOUND};
use gamelib_steamsvc::ports::Clock;
use gamelib_steamsvc::session::{AcquireRefusal, AcquireReply, SessionPolicy};
use gamelib_steamsvc::token::CachedToken;
use gamelib_steamsvc::trigger::AuthTriggerState;
use serde_json::{json, Value};

const FOLDER: &str = "/synthetic/app-folder";

struct PausedClock {
    start: tokio::time::Instant,
}

impl Clock for PausedClock {
    fn now_ms(&self) -> u64 {
        BASE_MS + self.start.elapsed().as_millis() as u64
    }
}

fn configure_call(reply: Result<Value, &str>) -> Value {
    let mut entry = json!({
        "channel": "steamcm_configure",
        "args": [{ "appFolder": FOLDER }],
        "leg": "main",
    });
    match reply {
        Ok(value) => entry["reply"] = value,
        Err(reject) => entry["reject"] = json!(reject),
    }
    entry
}

fn gate_over(calls: Vec<Value>) -> (Arc<ScriptedCm>, Arc<ConfigureGate>) {
    let cm = Arc::new(ScriptedCm::new(calls));
    let gate = Arc::new(ConfigureGate::new(cm.clone(), FOLDER.to_string()));
    (cm, gate)
}

/// Lets the other halves of a `join!` run.
async fn settle() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn concurrent_ensure_calls_share_one_configure() {
    let (cm, gate) = gate_over(vec![configure_call(Ok(json!({ "ok": true })))]);
    // Hold the one configure in flight so all three callers are genuinely concurrent.
    let finish = cm.hold("steamcm_configure");
    let release = async {
        settle().await;
        finish.notify_one();
    };
    let (a, b, c, ()) = tokio::join!(gate.ensure(), gate.ensure(), gate.ensure(), release);
    assert!(a && b && c);
    cm.finish()
        .expect("exactly one configure reached the CM, and it was made");
}

#[tokio::test(start_paused = true)]
async fn a_failed_boot_configure_does_not_strand_the_next_acquire() {
    let start = tokio::time::Instant::now();
    let cm = Arc::new(ScriptedCm::new(vec![
        // Boot: configure fails (the host is not ready yet).
        configure_call(Err("steamcm:wrap-host-missing")),
        // The next session operation retries it, and it holds.
        configure_call(Ok(json!({ "ok": true }))),
        json!({
            "channel": "steamcm_session_acquire",
            "args": [{ "refreshToken": "fake-refresh-token-0009", "reason": "user-install", "logonId": 0 }],
            "leg": "main",
            "reply": { "ok": true, "leaseId": 1, "steamId": "76561190000000001" }
        }),
        json!({
            "channel": "steamcm_licenses",
            "args": [{ "leaseId": 1 }],
            "leg": "main",
            "reply": { "ok": true, "result": [] }
        }),
    ]));
    let gate = Arc::new(ConfigureGate::new(cm.clone(), FOLDER.to_string()));
    let source = Arc::new(ScriptedTokenSource::new(
        vec![
            json!({ "op": "get", "slot": "steam-refresh-token", "atMs": 0, "reply": "fake-refresh-token-0009" }),
        ],
        start,
    ));
    let seed = json!({
        "isLoggedIn": true,
        "__internal__": { "gamelib": { "schemaVersion": 1 } }
    });
    let policy = SessionPolicy::new(
        cm.clone(),
        Arc::new(RecordingConfig::seeded(Some(&seed))),
        Arc::new(CachedToken::new(
            source.clone(),
            Arc::new(PausedClock { start }),
        )),
        Arc::new(AuthTriggerState::new()),
        Arc::new(RecordingSink::new()),
    )
    .with_configure_gate(gate.clone());

    assert!(!gate.ensure().await, "the boot configure failed");
    let reply = policy.acquire("user-install").await;
    assert!(
        reply.is_ok(),
        "the acquire retried the configure and then succeeded: {reply:?}"
    );
    cm.finish()
        .expect("configure twice, then the acquire and its licences");
    source.finish().expect("one keyring read");
}

#[tokio::test(start_paused = true)]
async fn a_failed_configure_answers_client_not_ready_and_is_not_cached() {
    let start = tokio::time::Instant::now();
    let cm = Arc::new(ScriptedCm::new(vec![
        configure_call(Err("steamcm:wrap-host-missing")),
        configure_call(Err("steamcm:wrap-host-missing")),
        configure_call(Err("steamcm:wrap-host-missing")),
    ]));
    let gate = Arc::new(ConfigureGate::new(cm.clone(), FOLDER.to_string()));
    let source = Arc::new(ScriptedTokenSource::new(
        vec![
            json!({ "op": "get", "slot": "steam-refresh-token", "atMs": 0, "reply": "fake-refresh-token-0009" }),
        ],
        start,
    ));
    let seed = json!({
        "isLoggedIn": true,
        "__internal__": { "gamelib": { "schemaVersion": 1 } }
    });
    let policy = SessionPolicy::new(
        cm.clone(),
        Arc::new(RecordingConfig::seeded(Some(&seed))),
        Arc::new(CachedToken::new(
            source.clone(),
            Arc::new(PausedClock { start }),
        )),
        Arc::new(AuthTriggerState::new()),
        Arc::new(RecordingSink::new()),
    )
    .with_configure_gate(gate);
    // Each call makes its own attempt, and neither sends an acquire.
    for _ in 0..2 {
        assert_eq!(
            policy.acquire("user-install").await,
            AcquireReply::Refused(AcquireRefusal::ClientNotReady)
        );
    }
    assert!(!policy.ensure_connected().await);
    cm.finish()
        .expect("three configure attempts and no session call behind them");
}

#[tokio::test(start_paused = true)]
async fn a_hung_configure_times_out_at_the_bound_and_the_next_call_retries() {
    let (cm, gate) = gate_over(vec![
        configure_call(Ok(json!({ "ok": true }))),
        configure_call(Ok(json!({ "ok": true }))),
    ]);
    // The first configure is recorded and then never answered.
    let _never = cm.hold("steamcm_configure");
    let started = tokio::time::Instant::now();
    assert!(!gate.ensure().await, "a configure that never answers fails");
    assert_eq!(started.elapsed(), CONFIGURE_BOUND);
    // Forgotten: the next call tries again and now holds.
    assert!(gate.ensure().await);
    assert_eq!(started.elapsed(), CONFIGURE_BOUND, "the retry cost no time");
    cm.finish().expect("two configure calls were made");
}

#[tokio::test(start_paused = true)]
async fn a_success_is_never_retried() {
    let (cm, gate) = gate_over(vec![configure_call(Ok(json!({ "ok": true })))]);
    for _ in 0..3 {
        assert!(gate.ensure().await);
    }
    assert!(gate.admit("steamcm_session_acquire").await);
    cm.finish().expect("one configure only");
}

#[tokio::test(start_paused = true)]
async fn a_sign_in_op_never_waits_on_the_gate() {
    let (cm, gate) = gate_over(vec![configure_call(Ok(json!({ "ok": true })))]);
    // The configure hangs. Ungated channels pass at once; a gated one waits out the bound and is refused.
    let _never = cm.hold("steamcm_configure");
    let started = tokio::time::Instant::now();
    for free in [
        "steamcm_signin_qr_start",
        "steamcm_signin_credentials_start",
        "steamcm_store_app_details",
        "steamcm_anon_close",
        "steamcm_configure",
    ] {
        assert!(!needs_configure(free));
        assert!(gate.admit(free).await, "{free}");
    }
    assert_eq!(started.elapsed(), std::time::Duration::ZERO);
    assert!(!gate.admit("steamcm_session_acquire").await);
    assert_eq!(started.elapsed(), CONFIGURE_BOUND);
}
