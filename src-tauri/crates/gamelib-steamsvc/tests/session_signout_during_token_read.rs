//! WR-01: the generation is captured BEFORE the token read, so a sign-out that lands during the (possibly
//! prompt-blocked) Keychain read is seen by the fence: no logon with the pre-sign-out token, no lease.

mod common;

use std::sync::{Arc, OnceLock};

use common::*;
use gamelib_steamsvc::ports::{Clock, PortFuture, TokenFailure, TokenSource};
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

/// A token source whose read signs the policy out first, as a sign-out landing mid-read does.
struct SignsOutDuringRead {
    policy: Arc<OnceLock<Arc<SessionPolicy>>>,
}

impl TokenSource for SignsOutDuringRead {
    fn read(&self, _trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>> {
        Box::pin(async move {
            self.policy.get().expect("policy wired").sign_out_fence();
            Ok(Some("synthetic".to_string()))
        })
    }
    fn write(&self, _token: String) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async { Ok(()) })
    }
    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test(start_paused = true)]
async fn a_sign_out_during_the_token_read_refuses_without_a_logon() {
    let cm = Arc::new(ScriptedCm::new(Vec::new()));
    let cell = Arc::new(OnceLock::new());
    let seed = json!({
        "isLoggedIn": true,
        "__internal__": { "gamelib": { "schemaVersion": 1 } }
    });
    let policy = Arc::new(SessionPolicy::new(
        cm.clone(),
        Arc::new(RecordingConfig::seeded(Some(&seed))),
        Arc::new(CachedToken::new(
            Arc::new(SignsOutDuringRead {
                policy: cell.clone(),
            }),
            Arc::new(FixedClock),
        )),
        Arc::new(AuthTriggerState::new()),
        Arc::new(RecordingSink::new()),
    ));
    cell.set(policy.clone()).ok().expect("set once");

    assert_eq!(
        policy.acquire("user-install").await,
        AcquireReply::Refused(AcquireRefusal::NotSignedIn)
    );
    cm.finish()
        .expect("no CM call: never logged on with the pre-sign-out token");
}
