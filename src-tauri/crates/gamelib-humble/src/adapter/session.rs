//! Humble's login state over the GET seam (`getSessionStatus` in `adapter.ts`, `libraryCookieHeader`).
//!
//! The session cookie is sent as an explicit `Cookie` header, never through reqwest's cookie jar: a
//! value starting `ory_session_` is sent as is, any other value as `_simpleauth_sess=<value>`. No
//! `Set-Cookie` side effect is kept, and no Humble GET follows a redirect.
//!
//! The headers are the ones the TypeScript sent on the wire (WIRE_HEADERS.json, the `transport: "http"`
//! entries): `Accept`, `Cookie`, `User-Agent` and an `Accept-Encoding` the real responses answered with
//! gzip. The decision on compression: the TypeScript (axios) sent `Accept-Encoding: gzip, compress,
//! deflate, br` on every GET and the real session-status, library page and chunk responses were
//! `responseCompression: "gzip"`, so the GETs send [`ACCEPT_ENCODING`] and reqwest's `gzip`, `brotli` and
//! `deflate` features decode what comes back. The POSTs no longer travel on reqwest, so their
//! compression is the webview's.

use std::time::Duration;

use super::{send, AdapterError};
use crate::ctx::HumbleCtx;
use crate::http::Request;
use crate::secrets::HumbleSlot;

pub const HUMBLE_BASE_URL: &str = "https://www.humblebundle.com";
pub const ORY_SESSION_COOKIE_PREFIX: &str = "ory_session_";

/// The browser user agent the TypeScript sent on the library page, the order page and the chunks.
pub const BROWSER_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";

/// What the TypeScript's axios sent as the user agent of the session-status request (WIRE_HEADERS.json
/// `session-status.fixedHeaders`): the request is pinned to the wire, so it is sent verbatim.
pub const SESSION_STATUS_UA: &str = "axios/1.20.0";

/// The codings reqwest decodes (`gzip`, `deflate`, `br`). The TypeScript's header also named
/// `compress`, a coding no server answers with and reqwest cannot decode.
pub const ACCEPT_ENCODING: &str = "gzip, deflate, br";

/// A GET times out at 15 s (`REQUEST_TIMEOUT_MS`): a hung request must become a transient error, not
/// a stall.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// The `Cookie` header value for a stored session value.
pub fn cookie_header(value: &str) -> String {
    if value.starts_with(ORY_SESSION_COOKIE_PREFIX) {
        value.to_string()
    } else {
        format!("_simpleauth_sess={value}")
    }
}

/// Login state of a stored or candidate Humble session, via `GET /api/auth/session-status`.
///
/// `Unknown` is any other answer on 200 (health undecided, never evidence of expiry). `Expired` is a
/// 302 to `auth.humblebundle.com` or a 401: the session is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Authenticated,
    Anonymous,
    Unknown,
    Expired,
}

/// The stored session value, read through the secret owner. `None` when there is none.
pub async fn read_session(ctx: &HumbleCtx) -> Option<String> {
    let value = ctx.secrets.get(ctx, HumbleSlot::Session).await;
    (!value.is_empty()).then_some(value)
}

/// The login state of the stored session. With no stored session the answer is `Anonymous`.
pub async fn session_status(ctx: &HumbleCtx) -> Result<SessionStatus, AdapterError> {
    match read_session(ctx).await {
        Some(cookie) => session_status_of(ctx, &cookie).await,
        None => Ok(SessionStatus::Anonymous),
    }
}

/// The login state of `cookie` (a candidate that is not stored yet, or the stored one). A network
/// failure is an error, like every other adapter call.
pub async fn session_status_of(
    ctx: &HumbleCtx,
    cookie: &str,
) -> Result<SessionStatus, AdapterError> {
    let _registrant = ctx.shutdown.register("humble-adapter");
    let response = send(
        ctx,
        Request::get(
            format!("{HUMBLE_BASE_URL}/api/auth/session-status"),
            REQUEST_TIMEOUT,
        )
        .header("Accept", "application/json")
        .header("Cookie", &cookie_header(cookie))
        .header("User-Agent", SESSION_STATUS_UA)
        .header("Accept-Encoding", ACCEPT_ENCODING),
    )
    .await?;
    Ok(match response.status {
        200 => status_of_body(&response.body),
        401 => SessionStatus::Expired,
        status if (300..400).contains(&status) => {
            if response
                .header("location")
                .is_some_and(|location| location.contains("auth.humblebundle.com"))
            {
                SessionStatus::Expired
            } else {
                SessionStatus::Unknown
            }
        }
        _ => SessionStatus::Unknown,
    })
}

fn status_of_body(body: &[u8]) -> SessionStatus {
    let parsed: Option<serde_json::Value> = serde_json::from_slice(body).ok();
    match parsed
        .as_ref()
        .and_then(|v| v.get("status"))
        .and_then(serde_json::Value::as_str)
    {
        Some("authenticated") => SessionStatus::Authenticated,
        Some("anonymous") => SessionStatus::Anonymous,
        _ => SessionStatus::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ory_value_is_sent_as_is_and_any_other_as_the_legacy_cookie() {
        assert_eq!(cookie_header("ory_session_x=abc"), "ory_session_x=abc");
        assert_eq!(cookie_header("abc"), "_simpleauth_sess=abc");
        assert_eq!(cookie_header(""), "_simpleauth_sess=");
    }

    #[test]
    fn the_body_decides_authenticated_anonymous_or_unknown() {
        assert_eq!(
            status_of_body(br#"{"status":"authenticated"}"#),
            SessionStatus::Authenticated
        );
        assert_eq!(
            status_of_body(br#"{"status":"anonymous","x":1}"#),
            SessionStatus::Anonymous
        );
        assert_eq!(status_of_body(b"null"), SessionStatus::Unknown);
        assert_eq!(status_of_body(b"not json"), SessionStatus::Unknown);
        assert_eq!(
            status_of_body(br#"{"status":"mystery"}"#),
            SessionStatus::Unknown
        );
        assert_eq!(status_of_body(br#"{"status":3}"#), SessionStatus::Unknown);
    }
}
