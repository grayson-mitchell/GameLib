//! The Humble server-action seam (Phase 94, debug `humble-library-cloudflare-403`).
//!
//! Cloudflare in front of `www.humblebundle.com` blocks every Next.js server-action POST (any POST
//! carrying `Next-Action`) from a client that is not a real browser network stack: Node's undici,
//! curl and reqwest/rustls all receive its 403 block page, while a real WKWebView page on `www`
//! running the same request receives 200. So the two server actions (`filterUserLibrary` and
//! `redeemEntitlementAction`) never travel on [`crate::http::Http`]. They go through
//! [`HumbleActionTransport`], which the shell implements over its hidden Humble webview
//! (`login_window/humble_action.rs`, wired in 94-26) and [`replay::ActionReplay`] serves in tests.
//!
//! Each request kind has exactly one seam: `Http` carries GETs (and the Steam store search),
//! `HumbleActionTransport` carries server actions. Neither falls back to the other.
//!
//! A server-action request holds a gamekey or a key, and the webview holds the session cookie, so
//! none of these types implements the standard formatting trait (a stray format call cannot print
//! a key), and no [`ActionError`] variant carries a URL, a path, a header or a body.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

#[cfg(feature = "testing")]
pub mod replay;
#[cfg(feature = "testing")]
pub use replay::{split_recorded, ActionReplay};

/// A boxed `Send` future, as [`crate::http::HttpFuture`] is for the HTTP seam.
pub type ActionFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, ActionError>> + Send + 'a>>;

/// The body of one action post.
pub enum ActionBody {
    /// Ordered `FormData` parts, with no `Content-Type` of its own (the engine writes the boundary).
    /// The caller owns the order: Humble's server decodes an empty form when the root part `0` is
    /// not last.
    Multipart(Vec<(String, String)>),
    /// A text body (`JSON.stringify` of the action's arguments).
    Text(String),
}

/// What a post does with a 3xx answer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActionRedirect {
    Follow,
    /// The page script cannot read a manual redirect's `Location`: the reply is an opaque redirect.
    Manual,
}

/// One post in an open session, field for field the shell's `ActionPostRequest`.
pub struct ActionPost {
    pub session_id: String,
    /// The same-origin request path with its query (`/home/library?page=2`).
    pub path: String,
    /// Lowercased names, only those the shell's allowlist admits (`accept`, `content-type`,
    /// `next-action`, `next-router-state-tree`, `next-url`). The webview owns the cookie, the origin,
    /// the referer and the user agent.
    pub headers: Vec<(String, String)>,
    pub body: ActionBody,
    /// A same-origin path (and query) the page presents as the referrer.
    pub referrer: Option<String>,
    pub redirect: ActionRedirect,
}

/// An opened session.
pub struct ActionOpened {
    pub session_id: String,
}

/// The `Response.type` the page's fetch reported.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActionReplyKind {
    Basic,
    Cors,
    Opaque,
    OpaqueRedirect,
    Other,
}

/// The result of one post. A non-2xx status, Cloudflare's 403 included, is a normal reply.
pub struct ActionReply {
    /// `0` for an opaque redirect.
    pub status: u16,
    pub body: String,
    pub content_type: Option<String>,
    pub redirected: bool,
    pub kind: ActionReplyKind,
}

/// Why a session could not be opened or a post produced no reply. Fixed categories only: no variant
/// carries a URL, a path, a header or a body.
#[derive(Clone, PartialEq, Eq)]
pub enum ActionError {
    /// The page landed on another host. An unauthenticated `/home/library` redirects to
    /// `auth.humblebundle.com`; the host is public, so it may be kept.
    Redirected { host: String },
    /// The page did not finish loading in time.
    PageTimeout,
    /// The page's own origin guard refused the post.
    OriginMismatch,
    /// Too many sessions are open.
    Busy,
    /// The session is not open (never was, or the idle watcher closed it).
    NoSession,
    /// The post did not answer in time.
    Timeout,
    /// The page's `fetch` failed.
    FetchFailed,
    /// The reply exceeded the size the page may send back.
    TooLarge,
    /// The session or its window closed under the post.
    Closed,
    /// The app is shutting down.
    Shutdown,
    /// No transport is wired in this context.
    Unavailable,
    /// The computer has no network, so no page was opened.
    Offline,
    /// The shell refused the request as malformed (a fixed reason word).
    Refused(&'static str),
}

/// The transport the shell implements. One hidden webview per session; a session is opened on a
/// Humble page, takes any number of posts, and is closed explicitly (the shell's idle close is a
/// backstop, not the plan).
pub trait HumbleActionTransport: Send + Sync {
    /// Opens a session on `page_url` (an `https://www.humblebundle.com/...` page). A page that ends
    /// off its origin answers [`ActionError::Redirected`].
    fn open(&self, page_url: String) -> ActionFuture<'_, ActionOpened>;

    /// Runs one post in the session's page.
    fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply>;

    /// Closes a session. Idempotent; `true` when a session was closed. Synchronous so a guard can
    /// call it from `Drop`.
    fn close(&self, session_id: &str) -> bool;
}

/// A transport for a context with no webview (a headless run, a unit test of an op that posts
/// nothing): every open answers [`ActionError::Unavailable`].
#[derive(Clone, Copy, Default)]
pub struct NoActionTransport;

impl HumbleActionTransport for NoActionTransport {
    fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
        Box::pin(async { Err(ActionError::Unavailable) })
    }

    fn post(&self, _post: ActionPost) -> ActionFuture<'_, ActionReply> {
        Box::pin(async { Err(ActionError::Unavailable) })
    }

    fn close(&self, _session_id: &str) -> bool {
        false
    }
}

/// Owns one open session and closes it when dropped, on every path: a return, an error, a `?` and a
/// future dropped at an await. The shell's 120 s idle close and its exit close are only the backstop.
pub struct ActionSessionGuard {
    transport: Arc<dyn HumbleActionTransport>,
    session_id: String,
}

impl ActionSessionGuard {
    /// Opens a session on `page_url` through `transport`.
    pub async fn open(
        transport: Arc<dyn HumbleActionTransport>,
        page_url: String,
    ) -> Result<ActionSessionGuard, ActionError> {
        let opened = transport.open(page_url).await?;
        Ok(ActionSessionGuard {
            transport,
            session_id: opened.session_id,
        })
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// One post in this session.
    pub fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply> {
        self.transport.post(post)
    }
}

impl Drop for ActionSessionGuard {
    fn drop(&mut self) {
        self.transport.close(&self.session_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Counting {
        opens: AtomicUsize,
        closes: AtomicUsize,
    }

    impl HumbleActionTransport for Counting {
        fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
            self.opens.fetch_add(1, Ordering::SeqCst);
            Box::pin(async {
                Ok(ActionOpened {
                    session_id: "s1".to_string(),
                })
            })
        }
        fn post(&self, _post: ActionPost) -> ActionFuture<'_, ActionReply> {
            Box::pin(async { Err(ActionError::FetchFailed) })
        }
        fn close(&self, _session_id: &str) -> bool {
            self.closes.fetch_add(1, Ordering::SeqCst);
            true
        }
    }

    #[tokio::test]
    async fn a_guard_closes_its_session_when_it_drops() {
        let transport = Arc::new(Counting::default());
        let guard = ActionSessionGuard::open(transport.clone(), "https://x.test/".to_string())
            .await
            .ok()
            .expect("the open succeeds");
        assert_eq!(guard.session_id(), "s1");
        assert_eq!(transport.closes.load(Ordering::SeqCst), 0);
        drop(guard);
        assert_eq!(transport.opens.load(Ordering::SeqCst), 1);
        assert_eq!(transport.closes.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_guard_in_a_dropped_future_still_closes() {
        let transport = Arc::new(Counting::default());
        let for_task = transport.clone();
        let task = tokio::spawn(async move {
            let _guard = ActionSessionGuard::open(for_task, "https://x.test/".to_string())
                .await
                .ok()
                .expect("the open succeeds");
            std::future::pending::<()>().await;
        });
        // Let the task open its session and park at the await, then drop its future.
        while transport.opens.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
        tokio::task::yield_now().await;
        task.abort();
        let _ = task.await;
        assert_eq!(transport.closes.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn the_unwired_transport_answers_unavailable_and_closes_nothing() {
        let transport = NoActionTransport;
        let opened = transport.open("https://x.test/".to_string()).await;
        assert!(matches!(opened, Err(ActionError::Unavailable)));
        assert!(!transport.close("anything"));
    }
}
