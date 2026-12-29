//! The login-window seam, shared by Humble (Phase 94) and Epic (Phase 91.1). The shell implements it
//! once over its Rust-owned login windows (`login_window/humble_*.rs`); the domain crates that need
//! cookie, storage and window ops take it as a trait object and depend on `gamelib-core` only, so
//! neither `gamelib-humble` nor `gamelib-legendary` depends on the other.
//!
//! `LoginCookie` and `CookieRead` carry a session value and have no `Debug`: a stray format call
//! cannot print one (T-94-53).

use std::future::Future;
use std::pin::Pin;

/// A boxed `Send` future of the login-window seam, as `ActionFuture` is for the action
/// seam. It owns what it needs (`'static`): the watch hands a pending `open` to a task of its own when it
/// ends before the window opened.
pub type LoginFuture<T> = Pin<Box<dyn Future<Output = Result<T, LoginWindowError>> + Send>>;

/// Why a login-window call produced nothing: a fixed word (`no-window`, `bad-args`, `failed`, ...),
/// never the shell's own message, which can carry a window label or an engine error text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginWindowError(pub &'static str);

/// One cookie of the login window's jar. It carries a session value, so it has no `Debug`: a stray
/// format call cannot print it (T-94-53).
pub struct LoginCookie {
    pub name: String,
    pub domain: Option<String>,
    pub value: String,
}

/// A jar read: every cookie of the jar counted (the liveness proof: a live jar holds some) and the
/// cookies that matched the filter.
pub struct CookieRead {
    pub total: u64,
    pub matched: Vec<LoginCookie>,
}

/// A main-frame navigation event of the login window. The page address is dropped: it can carry a
/// token, and no decision here reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavEvent {
    Started,
    Finished,
    /// The window was destroyed (the user closing it is the ordinary way to back out of a sign-in).
    Closed,
    /// The site answered the sign-in page with its own refusal instead of a page to sign in on.
    Refused,
}

/// What one web-storage category reports: a count, or that the engine cannot clear it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageCount {
    Count(u64),
    Unsupported,
}

impl StorageCount {
    /// The text a log line shows it as.
    pub fn text(self) -> String {
        match self {
            StorageCount::Count(n) => n.to_string(),
            StorageCount::Unsupported => "unsupported".to_string(),
        }
    }
}

/// The per-category report of an origin-scoped storage clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageClearReport {
    pub local_storage: StorageCount,
    pub session_storage: StorageCount,
    pub indexed_db: StorageCount,
    pub caches: StorageCount,
    pub service_workers: StorageCount,
}

/// The login-window seam the shell implements over its Rust-owned login windows
/// (`login_window/humble_*.rs`). Every method is one call of the existing window ops; the crate owns the
/// watch loop around them (D-03). The login poll reads through [`LoginWindow::cookies`] and never through
/// a per-URL cookie read, which macOS WKWebView answers wrongly for an apex-domain cookie.
///
/// A method records its call when it is CALLED, not when its future is first polled: the watch races each
/// future against its deadline, and the call has been made either way.
pub trait LoginWindow: Send + Sync {
    /// Opens a window on `url` with `user_agent`; resolves the window's label.
    fn open(&self, url: String, visible: bool, user_agent: String) -> LoginFuture<String>;

    /// The jar read filtered by `host` (the cookie's domain must cover the page host: the apex-domain
    /// cookie IS returned for a `www.` host) and by cookie name (empty: every name).
    fn cookies(&self, label: String, host: String, names: Vec<String>) -> LoginFuture<CookieRead>;

    /// The jar read in the OPPOSITE direction: the cookie's own domain first, `domain` second (the
    /// census of a clear).
    fn cookies_for_domain(
        &self,
        label: String,
        domain: String,
        names: Vec<String>,
    ) -> LoginFuture<CookieRead>;

    /// Drains the window's queued main-frame navigation events.
    fn take_events(&self, label: String) -> LoginFuture<Vec<NavEvent>>;

    /// Closes the window; `true` when a window with that label existed.
    fn close(&self, label: String) -> LoginFuture<bool>;

    /// The domain-scoped cookie clear (never a blanket wipe); how many cookies it deleted.
    fn clear_cookies(&self, label: String, domain: String) -> LoginFuture<u64>;

    /// The origin-scoped web-storage clear, in a hidden window the call opens and closes itself.
    fn clear_storage(&self, origin: String, user_agent: String) -> LoginFuture<StorageClearReport>;
}

/// The login window a context holds until the shell installs its own (legendary's `LegendaryCtx` takes it
/// in 91.1-09): every call resolves
/// `Err(LoginWindowError("no-window"))`, the fixed word for "there is no window to do that".
#[derive(Debug, Default, Clone, Copy)]
pub struct NoLoginWindow;

impl LoginWindow for NoLoginWindow {
    fn open(&self, _url: String, _visible: bool, _user_agent: String) -> LoginFuture<String> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn cookies(
        &self,
        _label: String,
        _host: String,
        _names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn cookies_for_domain(
        &self,
        _label: String,
        _domain: String,
        _names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn take_events(&self, _label: String) -> LoginFuture<Vec<NavEvent>> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn close(&self, _label: String) -> LoginFuture<bool> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn clear_cookies(&self, _label: String, _domain: String) -> LoginFuture<u64> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }

    fn clear_storage(
        &self,
        _origin: String,
        _user_agent: String,
    ) -> LoginFuture<StorageClearReport> {
        Box::pin(async { Err(LoginWindowError("no-window")) })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    use super::*;

    /// Drives a future that is ready at its first poll (every future here is). Core has no runtime.
    fn ready<T>(fut: LoginFuture<T>) -> Result<T, LoginWindowError> {
        fn clone(_: *const ()) -> RawWaker {
            RawWaker::new(std::ptr::null(), &VTABLE)
        }
        fn noop(_: *const ()) {}
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
        // SAFETY: every vtable function ignores its data pointer, so a null one is sound.
        let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
        let mut cx = Context::from_waker(&waker);
        let mut fut = fut;
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(out) => out,
            Poll::Pending => panic!("the test future was not ready at its first poll"),
        }
    }

    /// Records each call's name when the method is CALLED (the trait's contract), not when polled.
    struct Recorder {
        calls: Arc<Mutex<Vec<&'static str>>>,
    }

    impl Recorder {
        fn note(&self, name: &'static str) {
            self.calls.lock().unwrap().push(name);
        }
    }

    impl LoginWindow for Recorder {
        fn open(&self, _url: String, _visible: bool, _ua: String) -> LoginFuture<String> {
            self.note("open");
            Box::pin(async { Ok("w".to_string()) })
        }

        fn cookies(&self, _l: String, _h: String, _n: Vec<String>) -> LoginFuture<CookieRead> {
            self.note("cookies");
            Box::pin(async {
                Ok(CookieRead {
                    total: 0,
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
            self.note("cookies_for_domain");
            Box::pin(async {
                Ok(CookieRead {
                    total: 3,
                    matched: vec![LoginCookie {
                        name: "n".into(),
                        domain: None,
                        value: "v".into(),
                    }],
                })
            })
        }

        fn take_events(&self, _l: String) -> LoginFuture<Vec<NavEvent>> {
            self.note("take_events");
            Box::pin(async { Ok(vec![NavEvent::Finished]) })
        }

        fn close(&self, _l: String) -> LoginFuture<bool> {
            self.note("close");
            Box::pin(async { Ok(true) })
        }

        fn clear_cookies(&self, _l: String, _d: String) -> LoginFuture<u64> {
            self.note("clear_cookies");
            Box::pin(async { Ok(1) })
        }

        fn clear_storage(&self, _o: String, _ua: String) -> LoginFuture<StorageClearReport> {
            self.note("clear_storage");
            Box::pin(async {
                Ok(StorageClearReport {
                    local_storage: StorageCount::Count(2),
                    session_storage: StorageCount::Unsupported,
                    indexed_db: StorageCount::Count(0),
                    caches: StorageCount::Count(0),
                    service_workers: StorageCount::Count(0),
                })
            })
        }
    }

    #[test]
    fn a_dyn_login_window_records_calls_in_call_order_without_polling() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let window: Box<dyn LoginWindow> = Box::new(Recorder {
            calls: Arc::clone(&calls),
        });
        // Created and dropped unpolled: the call is still recorded, as the trait doc states.
        drop(window.open("https://x.test".into(), false, "ua".into()));
        let jar = ready(window.cookies_for_domain("w".into(), "x.test".into(), vec![])).unwrap();
        assert_eq!((jar.total, jar.matched.len()), (3, 1));
        let report = ready(window.clear_storage("https://x.test".into(), "ua".into())).unwrap();
        assert_eq!(report.local_storage.text(), "2");
        assert_eq!(report.session_storage.text(), "unsupported");
        assert_eq!(
            ready(window.clear_cookies("w".into(), "x.test".into())),
            Ok(1)
        );
        assert_eq!(ready(window.close("w".into())), Ok(true));
        assert_eq!(
            *calls.lock().unwrap(),
            [
                "open",
                "cookies_for_domain",
                "clear_storage",
                "clear_cookies",
                "close"
            ]
        );
    }

    #[test]
    fn no_login_window_answers_no_window_for_every_call() {
        let window: &dyn LoginWindow = &NoLoginWindow;
        let no_window = LoginWindowError("no-window");
        assert_eq!(
            ready(window.open("u".into(), true, "ua".into())),
            Err(no_window)
        );
        assert_eq!(ready(window.take_events("w".into())), Err(no_window));
        assert_eq!(ready(window.close("w".into())), Err(no_window));
        assert_eq!(
            ready(window.clear_cookies("w".into(), "d".into())),
            Err(no_window)
        );
        assert!(ready(window.cookies("w".into(), "h".into(), vec![])).is_err());
        assert!(ready(window.cookies_for_domain("w".into(), "d".into(), vec![])).is_err());
        assert!(ready(window.clear_storage("o".into(), "ua".into())).is_err());
    }
}
