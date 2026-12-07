//! Replays `golden/probe` (90-01, recorded from the TypeScript `SteamUser.probeCredentialPresence`) against
//! [`probe_credential_presence`] over the real `steam_store/config` row, an [`AuthTriggerState`] and a
//! [`CachedToken`] on the scripted source (90-02).
//!
//! The probe shares one `CachedToken` across a case's steps, as the shell shares one across the boot probe and
//! the first Refresh, so the second probe of a case must be served from the cache or the failure memo with no
//! keyring call: each step's call count is asserted against its recorded `keyring` list, and the scripted
//! source asserts each call's op, slot and `atMs`.
//!
//! The oracle's `signed-in-thrown-read` case injects a token store whose read REJECTS, which the real slot
//! store never does. [`CachedToken::read`] is total, so there is no rejection to inject: a source that cannot
//! answer (the crate's [`UnavailableTokenSource`], no keyring call) is the closest the Rust can come, and it
//! lands on the recorded `unknown`.
//!
//! Quick 261205-2aj removed the trigger's `unlocked` member from these recordings with the latch.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common::*;
use gamelib_steamsvc::ports::{
    Clock, PortFuture, TokenFailure, TokenSource, UnavailableTokenSource,
};
use gamelib_steamsvc::probe::probe_credential_presence;
use gamelib_steamsvc::token::CachedToken;
use gamelib_steamsvc::trigger::AuthTriggerState;
use serde_json::json;

const THROWN_READ_CASE: &str = "probe--signed-in-thrown-read-is-unknown";

struct PausedClock {
    start: tokio::time::Instant,
}

impl Clock for PausedClock {
    fn now_ms(&self) -> u64 {
        BASE_MS + self.start.elapsed().as_millis() as u64
    }
}

/// Counts the calls that reach the wrapped source.
struct Counting {
    inner: Arc<dyn TokenSource>,
    calls: AtomicUsize,
}

impl TokenSource for Counting {
    fn read(&self, trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.read(trigger)
    }
    fn write(&self, token: String) -> PortFuture<'_, Result<(), TokenFailure>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.write(token)
    }
    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.clear()
    }
}

async fn replay(case: &Case) -> Vec<String> {
    let start = tokio::time::Instant::now();
    let scripted = Arc::new(ScriptedTokenSource::for_case(case, start));
    let inner: Arc<dyn TokenSource> = if case.id == THROWN_READ_CASE {
        Arc::new(UnavailableTokenSource)
    } else {
        scripted.clone()
    };
    let source = Arc::new(Counting {
        inner,
        calls: AtomicUsize::new(0),
    });
    let token = CachedToken::new(source.clone(), Arc::new(PausedClock { start }));
    let config = RecordingConfig::seeded(case.seed_config());
    let trigger = AuthTriggerState::new();

    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        if step.op() != "probeCredentialPresence" {
            problems.push(format!(
                "{} step {index}: an op the oracle never recorded: {}",
                case.id,
                step.op()
            ));
            continue;
        }
        let before = source.calls.load(Ordering::SeqCst);
        let outcome = probe_credential_presence(&config, &trigger, &token).await;
        let result = json!({
            "outcome": outcome.as_str(),
            "label": trigger.current_label(),
        });
        if &result != step.result() {
            problems.push(format!(
                "{} step {index}: the result was {result}, the recording says {}",
                case.id,
                step.result()
            ));
        }
        let made = source.calls.load(Ordering::SeqCst) - before;
        // The thrown-read stand-in is not a keyring: its one call is no Keychain call.
        let keyring_made = if case.id == THROWN_READ_CASE { 0 } else { made };
        if keyring_made != step.keyring().len() {
            problems.push(format!(
                "{} step {index}: the Rust made {keyring_made} keyring calls, the recording says {}",
                case.id,
                step.keyring().len()
            ));
        }
        // The probe applies nothing itself: no sign-in outcome is recorded, and the config is untouched.
        if !step.outcomes().is_empty() {
            problems.push(format!(
                "{} step {index}: the recording holds sign-in outcomes the probe must not make",
                case.id
            ));
        }
    }
    if case.id != THROWN_READ_CASE {
        if let Err(left) = scripted.finish() {
            problems.extend(left.into_iter().map(|p| format!("{}: {p}", case.id)));
        }
    }
    problems
}

#[tokio::test(start_paused = true)]
async fn the_boot_probe_answers_and_reads_what_the_typescript_probe_did() {
    let (cases, manifest) = load_family("probe").expect("golden/probe loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "probe");
        problems.extend(replay(case).await);
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report(&format!(
        "golden probe: compared {compared} floor {}",
        manifest.floor
    ));
}

#[test]
fn the_oracle_thrown_read_case_is_in_the_family() {
    let (cases, _) = load_family("probe").expect("golden/probe loads");
    assert!(cases.iter().any(|c| c.id == THROWN_READ_CASE));
}
