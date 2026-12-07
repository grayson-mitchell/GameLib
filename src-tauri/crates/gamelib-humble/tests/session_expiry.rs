//! The sign-in probe over the path the sync uses (Phase 94, plan 33, CR-01).
//!
//! A vault cookie that Humble's `session-status` calls authenticated is not a usable session: the sync's
//! server-action posts run in the hidden webview, which reads the WebView jar, not the vault. After a
//! healthy vault verdict the probe therefore opens one action session on `/home/library` (the sync's own
//! open) and reads the answer: a signed-out open is `expired`, an opened session is `healthy` and is closed
//! at once, an open that could not be measured is `unknown` (it can never clear a latched flag), and a
//! context with no action transport keeps the vault verdict.
//!
//! The session-status GET is served by the recording the user goldens use; the open by an
//! [`ActionReplay`] whose next open a test scripts.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::Clock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_humble::action::{ActionError, ActionReplay};
use gamelib_humble::ctx::{HumbleCtx, HumbleLog, Platform};
use gamelib_humble::http::Replay;
use gamelib_humble::secrets::{HumbleSecretSource, HumbleSlot};
use gamelib_humble::stores::{load_config, set_config_flag, set_username, ConfigFlag};
use gamelib_humble::user::probe::{probe_session, ProbeOutcome, ProbeTrigger};
use gamelib_humble::user::sign_in::{auth_state_value, sign_in_probe};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use serde_json::{json, Value};

/// The value the secret source holds: any log line that carries it is a leak (T-94-80).
const COOKIE: &str = "ory_session_fake=LIVE-SECRET-COOKIE-VALUE";
const TEST_USER: &str = "fake-humble-user";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

struct FixedClock;

impl Clock for FixedClock {
    fn now_ms(&self) -> u64 {
        1_795_521_600_000
    }
}

#[derive(Default)]
struct RecordingEmitter(Mutex<Vec<Value>>);

impl FrontendEmitter for RecordingEmitter {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        self.0
            .lock()
            .unwrap()
            .push(json!({ "channel": channel, "payload": args }));
    }
}

#[derive(Default)]
struct RecordingLog(Mutex<Vec<String>>);

impl HumbleLog for RecordingLog {
    fn info(&self, line: &str) {
        self.0.lock().unwrap().push(format!("info {line}"));
    }
    fn warn(&self, line: &str) {
        self.0.lock().unwrap().push(format!("warn {line}"));
    }
    fn error(&self, line: &str) {
        self.0.lock().unwrap().push(format!("error {line}"));
    }
}

struct CookieSource;

impl HumbleSecretSource for CookieSource {
    fn get(&self, slot: HumbleSlot) -> Result<Option<String>, String> {
        Ok(match slot {
            HumbleSlot::Session => Some(COOKIE.to_string()),
            _ => None,
        })
    }
    fn set(&self, _slot: HumbleSlot, _value: &str) -> Result<(), String> {
        Ok(())
    }
    fn delete(&self, _slot: HumbleSlot) -> Result<(), String> {
        Ok(())
    }
    fn available(&self) -> Result<bool, String> {
        Ok(true)
    }
}

struct Rig {
    _home: FakeHome,
    ctx: HumbleCtx,
    emitter: Arc<RecordingEmitter>,
    log: Arc<RecordingLog>,
    action: Arc<ActionReplay>,
    replay: Arc<Replay>,
}

impl Rig {
    /// A rig whose session-status GET is served by the recorded user case `case`, and whose action
    /// transport is a fresh [`ActionReplay`] unless `with_transport` is false.
    fn over(case: &str, with_transport: bool) -> Rig {
        let home = FakeHome::new("humble-session-expiry-");
        let dir = fixtures().join("recorded/user").join(case);
        let replay = Arc::new(
            Replay::from_recorded(&dir)
                .unwrap_or_else(|e| panic!("recording {}: {e}", dir.display())),
        );
        let emitter = Arc::new(RecordingEmitter::default());
        let log = Arc::new(RecordingLog::default());
        let action = Arc::new(ActionReplay::none());
        let mut ctx = HumbleCtx::new(
            Arc::new(StoreHost::new()),
            home.root().to_path_buf(),
            Arc::new(FixedClock),
            Platform::Mac,
            Shutdown::new(),
            replay.clone(),
        )
        .with_emitter(emitter.clone())
        .with_log(log.clone())
        .with_secrets(Arc::new(CookieSource));
        if with_transport {
            ctx = ctx.with_action(action.clone());
        }
        Rig {
            _home: home,
            ctx,
            emitter,
            log,
            action,
            replay,
        }
    }

    fn healthy_vault(with_transport: bool) -> Rig {
        Rig::over("probe-authenticated-is-healthy", with_transport)
    }

    fn seed_signed_in(&self) {
        set_config_flag(&self.ctx, ConfigFlag::IsLoggedIn, true).expect("writes isLoggedIn");
        set_username(&self.ctx, TEST_USER).expect("writes the username");
    }

    fn expired(&self) -> Option<bool> {
        load_config(&self.ctx).ok().and_then(|c| c.expired)
    }

    fn auth_pushes(&self) -> Vec<Value> {
        self.emitter
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e["channel"] == "humbleAuthState")
            .cloned()
            .collect()
    }

    fn log_lines(&self) -> Vec<String> {
        self.log.0.lock().unwrap().clone()
    }

    /// No line holds the cookie, whole or in part (T-94-80).
    fn assert_no_cookie_in_the_log(&self) {
        for line in self.log_lines() {
            assert!(
                !line.contains("LIVE-SECRET") && !line.contains("ory_session"),
                "a log line leaks the cookie: {line}"
            );
        }
    }
}

fn redirected() -> ActionError {
    ActionError::Redirected {
        host: "auth.humblebundle.com".to_string(),
    }
}

#[tokio::test(start_paused = true)]
async fn a_vault_healthy_session_whose_action_page_redirects_probes_expired_and_latches() {
    let rig = Rig::healthy_vault(true);
    rig.action.script_open(redirected());
    rig.seed_signed_in();
    let answer = sign_in_probe(&rig.ctx, ProbeTrigger::BootProbe).await;
    assert_eq!(answer.outcome, ProbeOutcome::Expired);
    assert!(answer.applied);
    assert_eq!(rig.expired(), Some(true), "the flag latched");
    assert_eq!(
        rig.auth_pushes(),
        vec![json!({
            "channel": "humbleAuthState",
            "payload": [auth_state_value(Some(TEST_USER), true)],
        })],
        "one display-safe push"
    );
    assert_eq!(
        (rig.action.opens(), rig.action.closes()),
        (0, 0),
        "a redirected open creates no session"
    );
    rig.replay
        .finish()
        .expect("the session-status GET was made");
    rig.assert_no_cookie_in_the_log();
}

/// IN-08: an expired verdict is applied by one latch routine, so a config that is not signed in has no
/// session to expire on the sign-in probe's path either: nothing is written or pushed.
#[tokio::test(start_paused = true)]
async fn an_expired_verdict_against_a_not_signed_in_config_does_not_latch_and_pushes_nothing() {
    let rig = Rig::healthy_vault(true);
    rig.action.script_open(redirected());
    let answer = sign_in_probe(&rig.ctx, ProbeTrigger::BootProbe).await;
    assert_eq!(answer.outcome, ProbeOutcome::Expired);
    assert!(answer.applied, "the epoch did not move");
    assert_eq!(
        rig.expired(),
        None,
        "no flag is written for a signed-out config"
    );
    assert!(rig.auth_pushes().is_empty(), "nothing is pushed");
    rig.assert_no_cookie_in_the_log();
}

#[tokio::test(start_paused = true)]
async fn a_vault_healthy_session_whose_action_page_opens_probes_healthy_and_closes_it() {
    let rig = Rig::healthy_vault(true);
    let outcome = probe_session(&rig.ctx, ProbeTrigger::BootProbe).await;
    assert_eq!(outcome, ProbeOutcome::Healthy);
    assert_eq!(rig.action.opens(), 1);
    assert_eq!(
        rig.action.closes(),
        1,
        "the probe's session is closed at once"
    );
    assert_eq!(
        rig.action.opened_urls(),
        vec!["https://www.humblebundle.com/home/library".to_string()],
        "the probe opens the page the sync opens"
    );
    rig.action.finish().expect("no session left open");
    rig.replay
        .finish()
        .expect("the session-status GET was made");
    rig.assert_no_cookie_in_the_log();
}

#[tokio::test(start_paused = true)]
async fn an_unmeasurable_action_path_is_unknown_and_keeps_a_latched_flag() {
    for error in [ActionError::PageTimeout, ActionError::Busy] {
        let word = gamelib_humble::adapter::action_error_word(&error);
        let rig = Rig::healthy_vault(true);
        rig.action.script_open(error);
        rig.seed_signed_in();
        set_config_flag(&rig.ctx, ConfigFlag::Expired, true).expect("latches");
        let answer = sign_in_probe(&rig.ctx, ProbeTrigger::BootProbe).await;
        assert_eq!(answer.outcome, ProbeOutcome::Unknown, "{word}");
        assert_eq!(rig.expired(), Some(true), "{word}: the latch survives");
        assert!(rig.auth_pushes().is_empty(), "{word}: nothing pushed");
        assert!(
            rig.log_lines().iter().any(|line| line.contains(&format!(
                "the action path could not be measured ({word}), health unknown"
            ))),
            "{word}: the warning names the word: {:?}",
            rig.log_lines()
        );
        rig.assert_no_cookie_in_the_log();
    }
}

#[tokio::test(start_paused = true)]
async fn a_context_without_an_action_transport_keeps_the_vault_verdict() {
    let rig = Rig::healthy_vault(false);
    let outcome = probe_session(&rig.ctx, ProbeTrigger::BootProbe).await;
    assert_eq!(outcome, ProbeOutcome::Healthy);
    assert!(
        rig.log_lines()
            .iter()
            .all(|line| !line.contains("action path")),
        "the action stage added no line: {:?}",
        rig.log_lines()
    );
    assert_eq!(
        rig.action.opens(),
        0,
        "the unwired transport was not touched"
    );
    rig.assert_no_cookie_in_the_log();
}

#[tokio::test(start_paused = true)]
async fn an_anonymous_vault_opens_no_action_session() {
    let rig = Rig::over("probe-anonymous-is-expired", true);
    let outcome = probe_session(&rig.ctx, ProbeTrigger::BootProbe).await;
    assert_eq!(outcome, ProbeOutcome::Expired);
    assert_eq!(rig.action.opens(), 0, "no session for a signed-out vault");
    assert!(
        rig.action.opened_urls().is_empty(),
        "no open was even attempted"
    );
    rig.assert_no_cookie_in_the_log();
}
