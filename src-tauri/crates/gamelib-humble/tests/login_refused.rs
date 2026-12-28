//! The login watch over a sign-in page Humble refused (quick 261229-c3e): the shell reports the
//! refusal as [`NavEvent::Refused`], and the watch ends `refused`, stores and pushes nothing, and
//! closes its window once.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::Clock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_humble::ctx::{
    CookieRead, HumbleCtx, LoginFuture, LoginWindow, LoginWindowError, NavEvent, Platform,
    StorageClearReport,
};
use gamelib_humble::http::NoHttp;
use gamelib_humble::user::login::{start_login, LoginOutcome};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use serde_json::Value;

struct FixedClock;

impl Clock for FixedClock {
    fn now_ms(&self) -> u64 {
        1_795_521_600_000
    }
}

#[derive(Default)]
struct Pushes(Mutex<Vec<String>>);

impl FrontendEmitter for Pushes {
    fn emit(&self, channel: &str, _args: Vec<Value>) {
        self.0.lock().unwrap().push(channel.to_string());
    }
}

/// A window whose jar is live and holds no session cookie, and whose event drains are scripted.
#[derive(Default)]
struct FakeWindow {
    drains: Mutex<VecDeque<Vec<NavEvent>>>,
    closes: AtomicUsize,
    cookie_reads: AtomicUsize,
}

impl LoginWindow for FakeWindow {
    fn open(&self, _url: String, _visible: bool, _user_agent: String) -> LoginFuture<String> {
        Box::pin(async { Ok("loginwin-fake".to_string()) })
    }

    fn cookies(&self, _l: String, _h: String, _n: Vec<String>) -> LoginFuture<CookieRead> {
        self.cookie_reads.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {
            Ok(CookieRead {
                total: 1,
                matched: Vec::new(),
            })
        })
    }

    fn cookies_for_domain(
        &self,
        _l: String,
        _d: String,
        _n: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        Box::pin(async { Err(LoginWindowError("unexpected")) })
    }

    fn take_events(&self, _label: String) -> LoginFuture<Vec<NavEvent>> {
        let events = self.drains.lock().unwrap().pop_front().unwrap_or_default();
        Box::pin(async move { Ok(events) })
    }

    fn close(&self, _label: String) -> LoginFuture<bool> {
        self.closes.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(true) })
    }

    fn clear_cookies(&self, _label: String, _domain: String) -> LoginFuture<u64> {
        Box::pin(async { Err(LoginWindowError("unexpected")) })
    }

    fn clear_storage(&self, _origin: String, _ua: String) -> LoginFuture<StorageClearReport> {
        Box::pin(async { Err(LoginWindowError("unexpected")) })
    }
}

/// Runs one watch over the scripted drains; returns its outcome, the window and what was pushed.
async fn watch(
    drains: Vec<Vec<NavEvent>>,
) -> (LoginOutcome, Arc<FakeWindow>, Vec<String>, FakeHome) {
    let home = FakeHome::new("humble-login-refused-");
    let window = Arc::new(FakeWindow {
        drains: Mutex::new(drains.into()),
        ..FakeWindow::default()
    });
    let pushes = Arc::new(Pushes::default());
    let ctx = HumbleCtx::new(
        Arc::new(StoreHost::new()),
        home.root().to_path_buf(),
        Arc::new(FixedClock),
        Platform::Mac,
        Shutdown::new(),
        Arc::new(NoHttp),
    )
    .with_emitter(pushes.clone())
    .with_login(window.clone());
    let outcome = start_login(&ctx).await;
    let pushed = pushes.0.lock().unwrap().clone();
    (outcome, window, pushed, home)
}

#[tokio::test(start_paused = true)]
async fn a_refused_page_ends_the_watch_stores_nothing_and_closes_the_window_once() {
    let (outcome, window, pushed, home) = watch(vec![
        vec![NavEvent::Started, NavEvent::Finished],
        vec![NavEvent::Refused],
    ])
    .await;

    assert_eq!(outcome, LoginOutcome::Refused);
    assert_eq!(outcome.word(), "refused");
    assert_eq!(window.closes.load(Ordering::SeqCst), 1);
    // The first tick read the jar; the refusal ends the watch before the second read.
    assert_eq!(window.cookie_reads.load(Ordering::SeqCst), 1);
    assert_eq!(pushed, Vec::<String>::new());
    assert!(!home.root().join("humble_store/config.json").exists());
}

#[tokio::test(start_paused = true)]
async fn a_window_the_user_closed_in_the_same_drain_is_a_cancel() {
    let (outcome, window, pushed, _home) =
        watch(vec![vec![NavEvent::Refused, NavEvent::Closed]]).await;

    assert_eq!(outcome, LoginOutcome::Cancelled);
    assert_eq!(window.closes.load(Ordering::SeqCst), 1);
    assert_eq!(pushed, Vec::<String>::new());
}
