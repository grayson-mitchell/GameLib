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
