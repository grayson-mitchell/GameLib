//! D-19: once the process-wide shutdown token is cancelled, every acquire path refuses without a CM call or a
//! keyring read. The token cannot be un-cancelled, so this is its own test binary (a process of its own): no
//! other test shares the `gamelib_core::shutdown::global()` it cancels.

mod common;

use std::sync::Arc;

use common::*;
use gamelib_steamsvc::ports::Clock;
use gamelib_steamsvc::session::{AcquireRefusal, AcquireReply, SessionPolicy};
use gamelib_steamsvc::token::CachedToken;
use gamelib_steamsvc::trigger::AuthTriggerState;
use serde_json::json;

struct FixedClock;

impl Clock for FixedClock {
    fn now_ms(&self) -> u64 {
        BASE_MS
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_shutdown_token_refuses_every_acquire_without_a_call() {
    let start = tokio::time::Instant::now();
    let cm = Arc::new(ScriptedCm::new(Vec::new()));
    let source = Arc::new(ScriptedTokenSource::new(Vec::new(), start));
    let seed = json!({
        "isLoggedIn": true,
        "__internal__": { "gamelib": { "schemaVersion": 1 } }
    });
    let policy = SessionPolicy::new(
        cm.clone(),
        Arc::new(RecordingConfig::seeded(Some(&seed))),
        Arc::new(CachedToken::new(source.clone(), Arc::new(FixedClock))),
        Arc::new(AuthTriggerState::new()),
        Arc::new(RecordingSink::new()),
    );
    assert!(!policy.is_shutting_down());

    // Drain with a zero budget: it cancels the token, and nothing is registered.
    let still = gamelib_core::shutdown::global().drain(std::time::Duration::ZERO);
    assert!(still.is_empty());

    assert!(policy.is_shutting_down());
    assert_eq!(
        policy.acquire("user-install").await,
        AcquireReply::Refused(AcquireRefusal::ShuttingDown)
    );
    assert_eq!(
        policy
            .acquire_with_token("login", "synthetic".to_string())
            .await,
        AcquireReply::Refused(AcquireRefusal::ShuttingDown)
    );
    assert!(policy.acquire_open("prescreen").await.is_none());
    assert!(!policy.ensure_connected().await);
    cm.finish().expect("no CM call was made");
    source.finish().expect("no keyring read was made");
}
