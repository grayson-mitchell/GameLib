//! The Humble Next.js server-action adapter (Phase 94, plan 23): a port of `src/backend/humble/adapter.ts`
//! onto two seams.
//!
//! - Session status, the library page, the order page and the JS chunks are GETs, sent over
//!   [`crate::http::Http`] with the headers the TypeScript sent (D-05, Pitfall 4). The session cookie is
//!   an explicit `Cookie` header, never reqwest's jar, and no Humble GET follows a redirect (Pitfall 5,
//!   T-94-43).
//! - The two server actions (`filterUserLibrary`, `redeemEntitlementAction`) are POSTs, and Cloudflare
//!   blocks every Next-Action POST from a non-browser stack (debug `humble-library-cloudflare-403`). They
//!   travel through [`crate::action::HumbleActionTransport`] (`HumbleCtx.action`), posted from the app's
//!   own webview, and each call closes its session on every path through
//!   [`crate::action::ActionSessionGuard`].
//!
//! Every outcome a caller can act on is a [`Fetched`] (or [`session::SessionStatus`] and
//! [`redeem::RedeemResult`]); what the TypeScript threw (a 5xx, a transport failure) is an
//! [`AdapterError`]. Nothing here puts a cookie, a CSRF token, a gamekey, a key value or a URL query into
//! an error or a log line (T-94-44): errors are fixed categories, logs are fixed text and counts. The one
//! body that is logged is a library server action's 5xx answer of at most 256 bytes, bounded to 80
//! characters, with every non-printable character replaced and every run of 12 or more letters or digits
//! masked ([`server_error_head`]): a server error page is the only way to read why the server answered
//! 500, and it holds no user data. A 403 or 429 body is never logged ([`log_denied`]).

pub mod action_ids;
pub mod flight;
pub mod library_action;
// TEMPORARY (98.5-30, removed by 98.5-31): a debug-only probe, off unless GAMELIB_HUMBLE_PROBE=1.
#[cfg(debug_assertions)]
pub(crate) mod page_probe;
pub mod redeem;
pub mod session;

use std::time::Duration;

use crate::action::ActionError;
use crate::ctx::HumbleCtx;
use crate::http::{HttpError, Request, Response};

/// What an adapter call that reached Humble answered. A call that threw in the TypeScript is an
/// [`AdapterError`] instead. The payload can hold a revealed key, so `Debug` prints the variant only.
#[derive(Clone, PartialEq)]
pub enum Fetched<T> {
    Ok(T),
    /// A 401, a redirect to the auth host, or (for a server action) a page that landed off `www`.
    SessionExpired,
    /// A 403 or a 429.
    AccessDenied,
    /// An unrecognised shape, or an action id that could not be found. The text is a fixed category
    /// or a shape (a byte count), never a body.
    SchemaError(Option<String>),
}

impl<T> std::fmt::Debug for Fetched<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Fetched::Ok(_) => "Fetched::Ok(..)",
            Fetched::SessionExpired => "Fetched::SessionExpired",
            Fetched::AccessDenied => "Fetched::AccessDenied",
            Fetched::SchemaError(_) => "Fetched::SchemaError(..)",
        })
    }
}

/// Which call a 5xx belongs to; the word is the TypeScript's own error text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerCall {
    LibraryPage,
    LibraryAction,
    RedeemAction,
}

impl ServerCall {
    fn word(self) -> &'static str {
        match self {
            ServerCall::LibraryPage => "library page",
            ServerCall::LibraryAction => "library action",
            ServerCall::RedeemAction => "redeem action",
        }
    }
}

/// What the TypeScript threw: a 5xx, a timeout, a transport failure. Fixed categories only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterError {
    /// A 5xx answer: `library page 502`, `library action 500`, `redeem action 502` (the TS text).
    Server { call: ServerCall, status: u16 },
    /// An `Http` failure, as a fixed word (`timeout`, `network`, `too-large`, `cancelled`).
    Transport(&'static str),
    /// An action-transport failure, as a fixed word (see [`action_error_word`]).
    Action(&'static str),
    /// The app is shutting down.
    Shutdown,
}

impl std::fmt::Display for AdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AdapterError::Server { call, status } => write!(f, "{} {status}", call.word()),
            AdapterError::Transport(word) => write!(f, "request failed: {word}"),
            AdapterError::Action(word) => write!(f, "action failed: {word}"),
            AdapterError::Shutdown => f.write_str("stopped by shutdown"),
        }
    }
}

impl std::error::Error for AdapterError {}

/// One [`ActionError`] as a fixed word. No variant carries a URL, a path, a header or a body, and the
/// word names only the category.
pub fn action_error_word(error: &ActionError) -> &'static str {
    match error {
        ActionError::Redirected { .. } => "redirected",
        ActionError::PageTimeout => "page-timeout",
        ActionError::OriginMismatch => "origin-mismatch",
        ActionError::Busy => "busy",
        ActionError::NoSession => "no-session",
        ActionError::Timeout => "timeout",
        ActionError::FetchFailed => "fetch-failed",
        ActionError::TooLarge => "too-large",
        ActionError::Closed => "closed",
        ActionError::Shutdown => "shutdown",
        ActionError::Unavailable => "unavailable",
        ActionError::Refused(_) => "refused",
    }
}

/// An action-transport failure as the error a caller sees.
pub(crate) fn action_error(error: &ActionError) -> AdapterError {
    match error {
        ActionError::Shutdown => AdapterError::Shutdown,
        other => AdapterError::Action(action_error_word(other)),
    }
}

fn http_word(error: &HttpError) -> &'static str {
    match error {
        HttpError::Timeout => "timeout",
        HttpError::Network(_) => "network",
        HttpError::TooLarge => "too-large",
        HttpError::Cancelled => "cancelled",
    }
}

/// Sends one request over `ctx.http`, racing the shutdown token.
pub(crate) async fn send(ctx: &HumbleCtx, request: Request) -> Result<Response, AdapterError> {
    let token = ctx.shutdown.token();
    tokio::select! {
        biased;
        () = token.cancelled() => Err(AdapterError::Shutdown),
        sent = ctx.http.send(request) => sent.map_err(|e| AdapterError::Transport(http_word(&e))),
    }
}

/// Waits `ms` (a gap between requests), stopping at once on shutdown.
pub(crate) async fn gap(ctx: &HumbleCtx, ms: u64) -> Result<(), AdapterError> {
    let token = ctx.shutdown.token();
    tokio::select! {
        biased;
        () = token.cancelled() => Err(AdapterError::Shutdown),
        () = tokio::time::sleep(Duration::from_millis(ms)) => Ok(()),
    }
}

/// Whether a block page is Cloudflare's, by the page's own markers (the same ones the fixture
/// redaction rule keys on). Never a match on the requester's address.
pub(crate) fn is_edge_block(body: &str) -> bool {
    [
        "cf-error-details",
        "Cloudflare Ray ID",
        "cf-footer-ip",
        "Your IP",
    ]
    .iter()
    .any(|marker| body.contains(marker))
}

/// A HTTP failure of a server action as a log line: the call, the status and the byte count, and
/// whether the page is Cloudflare's own block page. Never the body.
pub(crate) fn log_denied(ctx: &HumbleCtx, what: &str, status: u16, body: &str) {
    ctx.warn(&format!(
        "Humble adapter: {what} HTTP failure diagnostic status={status} edgeBlock={} bodyBytes={}",
        is_edge_block(body),
        js_length(body)
    ));
}

/// The largest 5xx body whose head is logged, in bytes.
const SERVER_ERROR_BODY_MAX: usize = 256;
/// How many characters of a 5xx body the log shows.
const SERVER_ERROR_HEAD_CHARS: usize = 80;
/// The shortest run of letters or digits that is masked (a token, a key or a hash is longer).
const MASK_RUN: usize = 12;

/// The log's view of a small 5xx body: `None` over [`SERVER_ERROR_BODY_MAX`] bytes, otherwise the first
/// [`SERVER_ERROR_HEAD_CHARS`] characters after two rewrites made on the whole body (so a run cut by the
/// bound is still masked): every character outside printable ASCII becomes a dot, then every maximal
/// run of 12 or more ASCII letters or digits becomes `<masked>`.
pub(crate) fn server_error_head(body: &str) -> Option<String> {
    if body.len() > SERVER_ERROR_BODY_MAX {
        return None;
    }
    let printable: String = body
        .chars()
        .map(|c| if (' '..='~').contains(&c) { c } else { '.' })
        .collect();
    let mut masked = String::with_capacity(printable.len());
    let mut run = String::new();
    for c in printable.chars().chain(std::iter::once('\n')) {
        if c.is_ascii_alphanumeric() {
            run.push(c);
            continue;
        }
        if run.len() >= MASK_RUN {
            masked.push_str("<masked>");
        } else {
            masked.push_str(&run);
        }
        run.clear();
        if c != '\n' {
            masked.push(c);
        }
    }
    Some(masked.chars().take(SERVER_ERROR_HEAD_CHARS).collect())
}

/// The log line of a 5xx answer: the call, the status and the byte count, and, when `with_head` and the
/// body is small, its masked head. Only the library action asks for the head: a redeem answer can sit
/// next to a key in a shape the mask does not catch (a Steam key is runs of 5), so it logs counts only.
pub(crate) fn server_error_line(what: &str, status: u16, body: &str, with_head: bool) -> String {
    let mut line = format!(
        "Humble adapter: {what} server error diagnostic status={status} bodyBytes={}",
        js_length(body)
    );
    if let Some(head) = with_head.then(|| server_error_head(body)).flatten() {
        line.push_str(&format!(" head=\"{head}\""));
    }
    line
}

/// Logs [`server_error_line`] as a warning.
pub(crate) fn log_server_error(
    ctx: &HumbleCtx,
    what: &str,
    status: u16,
    body: &str,
    with_head: bool,
) {
    ctx.warn(&server_error_line(what, status, body, with_head));
}

/// The length JavaScript's `String.prototype.length` reports (UTF-16 code units), so a shape text such
/// as `bytes=27` equals the TypeScript's.
pub(crate) fn js_length(text: &str) -> usize {
    text.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_error_reads_as_the_typescripts_text() {
        let error = AdapterError::Server {
            call: ServerCall::LibraryPage,
            status: 502,
        };
        assert_eq!(error.to_string(), "library page 502");
        assert_eq!(
            AdapterError::Server {
                call: ServerCall::LibraryAction,
                status: 500
            }
            .to_string(),
            "library action 500"
        );
        assert_eq!(
            AdapterError::Server {
                call: ServerCall::RedeemAction,
                status: 502
            }
            .to_string(),
            "redeem action 502"
        );
    }

    #[test]
    fn every_action_error_renders_as_one_fixed_word() {
        let all = [
            (
                ActionError::Redirected {
                    host: "auth.humblebundle.com".to_string(),
                },
                "redirected",
            ),
            (ActionError::PageTimeout, "page-timeout"),
            (ActionError::OriginMismatch, "origin-mismatch"),
            (ActionError::Busy, "busy"),
            (ActionError::NoSession, "no-session"),
            (ActionError::Timeout, "timeout"),
            (ActionError::FetchFailed, "fetch-failed"),
            (ActionError::TooLarge, "too-large"),
            (ActionError::Closed, "closed"),
            (ActionError::Shutdown, "shutdown"),
            (ActionError::Unavailable, "unavailable"),
            (ActionError::Refused("bad-args"), "refused"),
        ];
        for (error, word) in &all {
            assert_eq!(action_error_word(error), *word);
        }
        // The redirect host is public, but even it is not part of the rendering.
        assert!(!action_error_word(&all[0].0).contains("humble"));
    }

    #[test]
    fn a_shutdown_is_its_own_error_and_other_action_errors_are_categories() {
        assert_eq!(action_error(&ActionError::Shutdown), AdapterError::Shutdown);
        assert_eq!(
            action_error(&ActionError::Timeout),
            AdapterError::Action("timeout")
        );
    }

    #[test]
    fn a_cloudflare_page_is_told_by_its_markers_not_by_the_word_blocked() {
        assert!(is_edge_block(
            "<div class=\"cf-error-details\">Cloudflare Ray ID: abc</div>"
        ));
        assert!(!is_edge_block("<html><title>Access blocked</title></html>"));
        assert!(!is_edge_block("{\"error\":\"forbidden\"}"));
    }

    #[test]
    fn a_plain_93_byte_body_shows_its_first_80_characters() {
        let body = "x ".repeat(46) + "ab"; // 94 bytes of short runs
        let head = server_error_head(&body).expect("a small body has a head");
        assert_eq!(head.chars().count(), 80);
        assert!(body.starts_with(&head));
        let line = server_error_line("library", 500, &body, true);
        assert!(line.contains("status=500 bodyBytes=94 head=\""), "{line}");
    }

    #[test]
    fn non_printable_characters_become_dots() {
        assert_eq!(
            server_error_head("a\tb\nc\u{e9}d\u{1F600}e").as_deref(),
            Some("a.b.c.d.e")
        );
    }

    #[test]
    fn a_run_of_twelve_letters_or_digits_is_masked_and_eleven_is_not() {
        assert_eq!(
            server_error_head("key=ABCDEFGHIJKL!").as_deref(),
            Some("key=<masked>!")
        );
        assert_eq!(
            server_error_head("key=ABCDEFGHIJK!").as_deref(),
            Some("key=ABCDEFGHIJK!")
        );
        assert_eq!(
            server_error_head("token 0123456789abcdef0123 end").as_deref(),
            Some("token <masked> end")
        );
        // The Steam key shape is runs of 5, which the mask cannot catch: the redeem call logs no head.
        let line = server_error_line("redeem", 502, "AAAAA-BBBBB-CCCCC", false);
        assert!(!line.contains("head="), "{line}");
        assert!(!line.contains("AAAAA"), "{line}");
    }

    #[test]
    fn a_run_that_crosses_the_bound_is_masked_before_the_cut() {
        let body = format!("{}{}", "-".repeat(70), "S".repeat(30));
        let head = server_error_head(&body).expect("under 256 bytes");
        assert_eq!(head, format!("{}<masked>", "-".repeat(70)));
    }

    #[test]
    fn a_body_over_256_bytes_logs_no_head() {
        let body = "a-".repeat(129);
        assert_eq!(server_error_head(&body), None);
        let line = server_error_line("library", 503, &body, true);
        assert!(line.ends_with("bodyBytes=258"), "{line}");
        assert!(server_error_head(&"a-".repeat(128)).is_some());
    }

    #[test]
    fn the_length_is_utf16_code_units() {
        assert_eq!(js_length("abc"), 3);
        assert_eq!(js_length("a\u{1F600}"), 3);
    }
}
