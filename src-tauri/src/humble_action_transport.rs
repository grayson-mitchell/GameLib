//! The shell's implementation of the Humble action transport (Phase 94, plan 26, D-26 as re-decided).
//!
//! Cloudflare in front of `www.humblebundle.com` blocks every Next.js server-action POST from a client
//! that is not a real browser network stack (debug `humble-library-cloudflare-403`), so the crate's two
//! server actions (the library page and the key reveal) never travel on its HTTP seam. They go through
//! `gamelib_humble::action::HumbleActionTransport`, and this is the implementation: [`ShellActionTransport`]
//! runs `open_action_session`, `post_action` and `close_action_session` from `login_window/humble_action.rs`,
//! the hidden Humble webview that posts from a real engine page context.
//!
//! What this file adds to that op, and nothing else:
//!
//! - Every crate request is built as the op's own JSON argument and parsed by the op's own validation
//!   (`action_open_args`, `action_post_args`: an https Humble page only, the header allowlist, same-origin
//!   paths, size bounds), so a request from the crate passes exactly the checks a TypeScript caller does
//!   (T-94-72). The request reaches the page as one JSON value, never spliced into code.
//! - The open and the post each BLOCK their thread on the page-load and reply channels (up to 24 s and
//!   30 s), so each runs on the blocking pool and never on the main thread, which delivers those events.
//!   Each already holds the op's own `humble_action` shutdown registrant and watches the token.
//! - Every `humble_action_*` error string maps to a fixed [`ActionError`] category; only a redirect's host
//!   (public, and the sign-in signal) survives. No URL, path, header or body is kept.
//!
//! The session cookie never passes through here: the webview's own jar sends it. Nothing here logs; the
//! op writes its own status-and-count lines to `gamelib.log`. The request and reply types do not derive
//! the standard formatting trait, so a stray format call cannot print a revealed key.

use super::*;

use std::future::Future;
use std::pin::Pin;

use gamelib_humble::action::{
    ActionBody, ActionError, ActionFuture, ActionOpened, ActionPost, ActionRedirect, ActionReply,
    ActionReplyKind, HumbleActionTransport,
};

/// The user agent the hidden window opens with. `None` is the engine's own default, the fingerprint the
/// debug's WKWebView 200 was measured with. If a live gate post shows Cloudflare's block page, reopening
/// with the login window's user agent is this one-line change (the op takes it as `userAgent`).
pub(crate) const ACTION_USER_AGENT: Option<&str> = None;

/// The shell's transport: one hidden webview per session, over the app handle.
pub(crate) struct ShellActionTransport {
    app: AppHandle,
}

impl ShellActionTransport {
    pub(crate) fn new(app: AppHandle) -> ShellActionTransport {
        ShellActionTransport { app }
    }
}

/// What the offline check answers: `true` when the computer has no network right now.
pub(crate) type OfflineFuture = Pin<Box<dyn Future<Output = bool> + Send>>;

/// The injected check behind [`OfflineGate`].
pub(crate) type OfflineCheck = Arc<dyn Fn() -> OfflineFuture + Send + Sync>;

/// A gate in front of the hidden Humble page: with the network off, an open answers
/// [`ActionError::Offline`] without a window ever existing.
///
/// Why it exists: a page load with no network raises no load event at all (`started=0 finished=0
/// last-host=none`), so the open's page bound always runs out in full, 20 s, before the sync can fail.
/// The machine knows at once, so the check is asked first. `ACTION_PAGE_TIMEOUT` is left alone: it is the
/// bound for a network that is there but slow. The check is asked once per open and never at construction.
/// `post` and `close` go straight to the inner transport, whatever the check says. The gate logs nothing
/// of its own: the sync names the class from the error's fixed word.
pub(crate) struct OfflineGate {
    inner: Arc<dyn HumbleActionTransport>,
    offline: OfflineCheck,
}

impl OfflineGate {
    pub(crate) fn new(inner: Arc<dyn HumbleActionTransport>, offline: OfflineCheck) -> OfflineGate {
        OfflineGate { inner, offline }
    }
}

impl HumbleActionTransport for OfflineGate {
    fn open(&self, page_url: String) -> ActionFuture<'_, ActionOpened> {
        Box::pin(async move {
            if (self.offline)().await {
                return Err(ActionError::Offline);
            }
            self.inner.open(page_url).await
        })
    }

    fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply> {
        self.inner.post(post)
    }

    fn close(&self, session_id: &str) -> bool {
        self.inner.close(session_id)
    }
}

/// The `humble_action_open` argument for `page_url`.
fn open_args(page_url: &str) -> Value {
    let mut args = serde_json::Map::new();
    args.insert("pageUrl".to_string(), Value::String(page_url.to_string()));
    if let Some(user_agent) = ACTION_USER_AGENT {
        args.insert(
            "userAgent".to_string(),
            Value::String(user_agent.to_string()),
        );
    }
    Value::Object(args)
}

fn pairs(items: &[(String, String)], lower: bool) -> Value {
    Value::Array(
        items
            .iter()
            .map(|(name, value)| {
                let name = if lower {
                    name.to_ascii_lowercase()
                } else {
                    name.clone()
                };
                serde_json::json!({ "name": name, "value": value })
            })
            .collect(),
    )
}

/// The `humble_action_post` argument for one crate post. Header names are lowercased here (the op's
/// allowlist is lowercase and re-checks them); a name the allowlist does not admit is the op's refusal,
/// not this function's.
fn post_args(post: &ActionPost) -> Value {
    let mut args = serde_json::Map::new();
    args.insert(
        "sessionId".to_string(),
        Value::String(post.session_id.clone()),
    );
    args.insert("path".to_string(), Value::String(post.path.clone()));
    args.insert("headers".to_string(), pairs(&post.headers, true));
    match &post.body {
        ActionBody::Multipart(parts) => {
            args.insert("bodyKind".to_string(), Value::String("multipart".into()));
            args.insert("parts".to_string(), pairs(parts, false));
        }
        ActionBody::Text(text) => {
            args.insert("bodyKind".to_string(), Value::String("text".into()));
            args.insert("text".to_string(), Value::String(text.clone()));
        }
    }
    if let Some(referrer) = &post.referrer {
        args.insert("referrer".to_string(), Value::String(referrer.clone()));
    }
    args.insert(
        "redirect".to_string(),
        Value::String(
            match post.redirect {
                ActionRedirect::Follow => "follow",
                ActionRedirect::Manual => "manual",
            }
            .to_string(),
        ),
    );
    Value::Object(args)
}

/// A hostname as the redirect error carries one: letters, digits, dots and hyphens, bounded. Anything
/// else is not a host this layer will pass on.
fn is_hostname(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['.', '-'])
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// One `humble_action_*` error string as its [`ActionError`]. Every trailing detail is dropped (a fetch
/// failure's text, an engine's error text, a validation field), except a redirect's host.
pub(crate) fn map_action_error(text: &str) -> ActionError {
    if let Some(host) = text.strip_prefix("humble_action_open:redirected:") {
        return ActionError::Redirected {
            host: if is_hostname(host) {
                host.to_string()
            } else {
                "unknown".to_string()
            },
        };
    }
    match text {
        "humble_action_open:page-timeout" => return ActionError::PageTimeout,
        "humble_action_open:too-many-sessions" => return ActionError::Busy,
        "humble_action_open:window-closed" | "humble_action_post:session-closed" => {
            return ActionError::Closed
        }
        "humble_action_open:shutdown" | "humble_action_post:shutdown" => {
            return ActionError::Shutdown
        }
        "humble_action_post:no-session" => return ActionError::NoSession,
        "humble_action_post:timeout" => return ActionError::Timeout,
        "humble_action_post:origin-mismatch" => return ActionError::OriginMismatch,
        "humble_action_post:response-too-large" => return ActionError::TooLarge,
        "humble_action_post:bad-payload" => return ActionError::Refused("bad-payload"),
        _ => {}
    }
    if text.starts_with("humble_action_post:fetch-failed:") {
        return ActionError::FetchFailed;
    }
    for (prefix, word) in [
        ("humble_action_open:bad-args", "bad-args"),
        ("humble_action_post:bad-args", "bad-args"),
        ("humble_action_open:window:", "window"),
        ("humble_action_post:script:", "script"),
    ] {
        if text.starts_with(prefix) {
            return ActionError::Refused(word);
        }
    }
    ActionError::Refused("unknown")
}

/// The post op's `{status, body, contentType, url, redirected, type}` as an [`ActionReply`]. The `url` is
/// dropped: the crate has no use for it and it would carry a path.
pub(crate) fn map_reply(result: &Value) -> Result<ActionReply, ActionError> {
    let status = result
        .get("status")
        .and_then(Value::as_u64)
        .and_then(|status| u16::try_from(status).ok())
        .ok_or(ActionError::Refused("bad-payload"))?;
    let body = result
        .get("body")
        .and_then(Value::as_str)
        .ok_or(ActionError::Refused("bad-payload"))?
        .to_string();
    Ok(ActionReply {
        status,
        body,
        content_type: result
            .get("contentType")
            .and_then(Value::as_str)
            .map(str::to_string),
        redirected: result
            .get("redirected")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        kind: match result.get("type").and_then(Value::as_str) {
            Some("basic") => ActionReplyKind::Basic,
            Some("cors") => ActionReplyKind::Cors,
            Some("opaque") => ActionReplyKind::Opaque,
            Some("opaqueredirect") => ActionReplyKind::OpaqueRedirect,
            _ => ActionReplyKind::Other,
        },
    })
}

impl HumbleActionTransport for ShellActionTransport {
    fn open(&self, page_url: String) -> ActionFuture<'_, ActionOpened> {
        let app = self.app.clone();
        Box::pin(async move {
            let request = crate::login_window::action_open_args(&[open_args(&page_url)])
                .map_err(|e| map_action_error(&e))?;
            let opened = tauri::async_runtime::spawn_blocking(move || {
                crate::login_window::open_action_session(&app, &request)
            })
            .await
            // The blocking task panicked or was dropped with the runtime: nothing is open.
            .map_err(|_| ActionError::Closed)?
            .map_err(|e| map_action_error(&e))?;
            Ok(ActionOpened {
                session_id: opened.session_id,
            })
        })
    }

    fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply> {
        Box::pin(async move {
            let request = crate::login_window::action_post_args(&[post_args(&post)])
                .map_err(|e| map_action_error(&e))?;
            let result = tauri::async_runtime::spawn_blocking(move || {
                crate::login_window::post_action(&request)
            })
            .await
            .map_err(|_| ActionError::Closed)?
            .map_err(|e| map_action_error(&e))?;
            map_reply(&result)
        })
    }

    fn close(&self, session_id: &str) -> bool {
        crate::login_window::close_action_session(session_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// `assert_eq!` for an [`ActionError`], which has equality but deliberately no `Debug`.
    macro_rules! is_error {
        ($got:expr, $want:expr) => {
            assert!($got == $want, "the error is not the expected category")
        };
        ($got:expr, $want:expr, $($note:tt)+) => {
            assert!($got == $want, $($note)+)
        };
    }

    fn post_with(headers: &[(&str, &str)], body: ActionBody) -> ActionPost {
        ActionPost {
            session_id: "s1".to_string(),
            path: "/home/library".to_string(),
            headers: headers
                .iter()
                .map(|(n, v)| ((*n).to_string(), (*v).to_string()))
                .collect(),
            body,
            referrer: Some("/home/library".to_string()),
            redirect: ActionRedirect::Manual,
        }
    }

    fn mapped(text: &str) -> ActionError {
        map_action_error(text)
    }

    #[test]
    fn every_open_error_string_maps_to_its_category() {
        is_error!(
            mapped("humble_action_open:redirected:auth.humblebundle.com"),
            ActionError::Redirected {
                host: "auth.humblebundle.com".to_string()
            }
        );
        is_error!(
            mapped("humble_action_open:redirected:unknown"),
            ActionError::Redirected {
                host: "unknown".to_string()
            }
        );
        is_error!(
            mapped("humble_action_open:page-timeout"),
            ActionError::PageTimeout
        );
        is_error!(
            mapped("humble_action_open:too-many-sessions"),
            ActionError::Busy
        );
        is_error!(
            mapped("humble_action_open:window-closed"),
            ActionError::Closed
        );
        is_error!(mapped("humble_action_open:shutdown"), ActionError::Shutdown);
        for refused in [
            "humble_action_open:bad-args",
            "humble_action_open:bad-args:pageUrl",
            "humble_action_open:bad-args:userAgent",
        ] {
            is_error!(
                mapped(refused),
                ActionError::Refused("bad-args"),
                "{refused}"
            );
        }
        is_error!(
            mapped("humble_action_open:window:the engine said something with a path /Users/x"),
            ActionError::Refused("window")
        );
        is_error!(
            mapped("humble_action_open:bad-url"),
            ActionError::Refused("unknown")
        );
    }

    #[test]
    fn every_post_error_string_maps_to_its_category() {
        is_error!(
            mapped("humble_action_post:no-session"),
            ActionError::NoSession
        );
        is_error!(mapped("humble_action_post:timeout"), ActionError::Timeout);
        is_error!(
            mapped("humble_action_post:origin-mismatch"),
            ActionError::OriginMismatch
        );
        is_error!(
            mapped("humble_action_post:response-too-large"),
            ActionError::TooLarge
        );
        is_error!(
            mapped("humble_action_post:session-closed"),
            ActionError::Closed
        );
        is_error!(mapped("humble_action_post:shutdown"), ActionError::Shutdown);
        is_error!(
            mapped(
                "humble_action_post:fetch-failed:TypeError: Failed to fetch https://x/y?k=SECRET"
            ),
            ActionError::FetchFailed
        );
        is_error!(
            mapped("humble_action_post:bad-payload"),
            ActionError::Refused("bad-payload")
        );
        is_error!(
            mapped("humble_action_post:script:the engine's own text"),
            ActionError::Refused("script")
        );
        is_error!(
            mapped("humble_action_post:bad-args:headers"),
            ActionError::Refused("bad-args")
        );
        // Anything else is refused with a fixed word, whatever it says.
        is_error!(
            mapped("something else entirely: SECRET-KEY"),
            ActionError::Refused("unknown")
        );
        is_error!(mapped(""), ActionError::Refused("unknown"));
    }

    #[test]
    fn a_redirect_keeps_only_a_real_hostname() {
        for bad in [
            "",
            "host/with/path",
            "host?q=SECRET",
            "a b",
            ".leading",
            "-leading",
            "user@host",
            "host:8080",
        ] {
            is_error!(
                mapped(&format!("humble_action_open:redirected:{bad}")),
                ActionError::Redirected {
                    host: "unknown".to_string()
                },
                "{bad:?}"
            );
        }
        let long = "a".repeat(254);
        is_error!(
            mapped(&format!("humble_action_open:redirected:{long}")),
            ActionError::Redirected {
                host: "unknown".to_string()
            }
        );
    }

    #[test]
    fn a_text_post_becomes_the_ops_argument_and_passes_its_validation() {
        let post = post_with(
            &[
                ("Accept", "text/x-component"),
                ("Content-Type", "text/plain;charset=UTF-8"),
                ("Next-Action", "abc"),
            ],
            ActionBody::Text("[\"k\",\"steam\",\"$undefined\"]".to_string()),
        );
        let args = post_args(&post);
        let names: Vec<&str> = args["headers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["accept", "content-type", "next-action"]);
        assert_eq!(args["bodyKind"], "text");
        assert_eq!(args["text"], "[\"k\",\"steam\",\"$undefined\"]");
        assert_eq!(args["referrer"], "/home/library");
        assert_eq!(args["redirect"], "manual");
        assert!(args.get("parts").is_none());
        let parsed = crate::login_window::action_post_args(&[args]).expect("the op accepts it");
        assert_eq!(parsed.session_id, "s1");
        assert_eq!(parsed.path, "/home/library");
        assert!(matches!(
            parsed.body,
            crate::login_window::ActionBody::Text(_)
        ));
        assert!(parsed.redirect == crate::login_window::ActionRedirect::Manual);
    }

    #[test]
    fn a_multipart_post_keeps_its_parts_in_order_and_sets_no_content_type() {
        let post = ActionPost {
            redirect: ActionRedirect::Follow,
            referrer: None,
            ..post_with(
                &[("accept", "text/x-component"), ("next-action", "abc")],
                ActionBody::Multipart(vec![
                    ("1_page".to_string(), "2".to_string()),
                    ("0".to_string(), "[\"$K1\"]".to_string()),
                ]),
            )
        };
        let args = post_args(&post);
        assert_eq!(args["bodyKind"], "multipart");
        assert_eq!(args["redirect"], "follow");
        assert!(args.get("referrer").is_none());
        assert!(args.get("text").is_none());
        let parts: Vec<&str> = args["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(parts, ["1_page", "0"], "the caller owns the order");
        let parsed = crate::login_window::action_post_args(&[args]).expect("the op accepts it");
        assert!(matches!(
            parsed.body,
            crate::login_window::ActionBody::Multipart(ref p) if p.len() == 2 && p[1].0 == "0"
        ));
    }

    #[test]
    fn a_header_the_allowlist_does_not_admit_is_refused_by_the_op_and_maps_to_a_fixed_word() {
        for name in [
            "Cookie",
            "Origin",
            "Referer",
            "User-Agent",
            "Host",
            "X-Other",
        ] {
            let post = post_with(&[(name, "v")], ActionBody::Text("x".to_string()));
            let refused = match crate::login_window::action_post_args(&[post_args(&post)]) {
                Ok(_) => panic!("{name} must be refused"),
                Err(text) => text,
            };
            assert_eq!(refused, "humble_action_post:bad-args:headers", "{name}");
            is_error!(map_action_error(&refused), ActionError::Refused("bad-args"));
        }
        // A cross-origin referrer and a path off the origin are the op's refusals too.
        let mut post = post_with(&[], ActionBody::Text("x".to_string()));
        post.referrer = Some("//evil.example/x".to_string());
        assert!(crate::login_window::action_post_args(&[post_args(&post)]).is_err());
        post.referrer = None;
        post.path = "https://evil.example/x".to_string();
        assert!(crate::login_window::action_post_args(&[post_args(&post)]).is_err());
    }

    #[test]
    fn the_open_argument_names_a_page_and_no_user_agent_by_default() {
        let args = open_args("https://www.humblebundle.com/home/library");
        assert_eq!(args["pageUrl"], "https://www.humblebundle.com/home/library");
        assert_eq!(ACTION_USER_AGENT, None);
        assert!(args.get("userAgent").is_none());
        let parsed = crate::login_window::action_open_args(&[args]).expect("the op accepts it");
        assert!(parsed.user_agent.is_none());
        // Only a Humble page opens: the op refuses the rest before any window exists.
        for bad in [
            "https://evil.example/",
            "http://www.humblebundle.com/",
            "https://www.humblebundle.com.evil.example/",
            "https://user@www.humblebundle.com/",
        ] {
            assert!(
                crate::login_window::action_open_args(&[open_args(bad)]).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_reply_maps_its_six_fields_and_drops_the_url() {
        let reply = map_reply(&json!({
            "status": 200,
            "body": "0:{}\n",
            "contentType": "text/x-component",
            "url": "https://www.humblebundle.com/home/library/content/SECRET",
            "redirected": false,
            "type": "basic"
        }))
        .ok()
        .expect("a reply");
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, "0:{}\n");
        assert_eq!(reply.content_type.as_deref(), Some("text/x-component"));
        assert!(!reply.redirected);
        assert!(reply.kind == ActionReplyKind::Basic);

        // Cloudflare's block page is a normal reply, not an error.
        let blocked = map_reply(&json!({
            "status": 403, "body": "<html>blocked</html>", "contentType": "text/html",
            "url": null, "redirected": false, "type": "basic"
        }))
        .ok()
        .expect("a 403 is a reply");
        assert_eq!(blocked.status, 403);

        // An opaque redirect is status 0 with no content type.
        let opaque = map_reply(&json!({
            "status": 0, "body": "", "contentType": null, "url": "", "redirected": false,
            "type": "opaqueredirect"
        }))
        .ok()
        .expect("an opaque redirect");
        assert_eq!(opaque.status, 0);
        assert!(opaque.content_type.is_none());
        assert!(opaque.kind == ActionReplyKind::OpaqueRedirect);

        for (word, kind) in [
            ("cors", ActionReplyKind::Cors),
            ("opaque", ActionReplyKind::Opaque),
            ("default", ActionReplyKind::Other),
        ] {
            let reply = map_reply(&json!({ "status": 200, "body": "", "type": word }))
                .ok()
                .expect("a reply");
            assert!(reply.kind == kind, "{word}");
        }
    }

    #[test]
    fn a_reply_without_a_status_or_a_body_is_refused_with_a_fixed_word() {
        for bad in [
            json!({}),
            json!({ "status": 200 }),
            json!({ "body": "x" }),
            json!({ "status": "200", "body": "x" }),
            json!({ "status": 70000, "body": "x" }),
        ] {
            match map_reply(&bad) {
                Err(ActionError::Refused("bad-payload")) => {}
                _ => panic!("{bad} must be refused as a bad payload"),
            }
        }
    }

    /// A transport that counts what reaches it.
    #[derive(Default)]
    struct Counting {
        opens: std::sync::atomic::AtomicUsize,
        posts: std::sync::atomic::AtomicUsize,
        closes: std::sync::atomic::AtomicUsize,
    }

    impl HumbleActionTransport for Counting {
        fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
            self.opens.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Box::pin(async {
                Ok(ActionOpened {
                    session_id: "s".to_string(),
                })
            })
        }
        fn post(&self, _post: ActionPost) -> ActionFuture<'_, ActionReply> {
            self.posts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Box::pin(async { Err(ActionError::Timeout) })
        }
        fn close(&self, _session_id: &str) -> bool {
            self.closes
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            true
        }
    }

    #[test]
    fn the_offline_gate_passes_post_and_close_through_whatever_the_check_says() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let inner = Arc::new(Counting::default());
        let asked = Arc::new(AtomicUsize::new(0));
        let check: OfflineCheck = {
            let asked = Arc::clone(&asked);
            Arc::new(move || {
                asked.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { true }) as OfflineFuture
            })
        };
        let gate = OfflineGate::new(inner.clone(), check);
        // Built, not asked: nothing runs at construction.
        assert_eq!(asked.load(Ordering::SeqCst), 0);
        let reply = tauri::async_runtime::block_on(
            gate.post(post_with(&[], ActionBody::Text("x".to_string()))),
        );
        is_error!(reply.err().expect("the inner answer"), ActionError::Timeout);
        assert!(gate.close("s"));
        assert_eq!(inner.posts.load(Ordering::SeqCst), 1);
        assert_eq!(inner.closes.load(Ordering::SeqCst), 1);
        assert_eq!(
            asked.load(Ordering::SeqCst),
            0,
            "post and close ask nothing"
        );
        // An open asks once, and offline never reaches the inner transport.
        let opened =
            tauri::async_runtime::block_on(gate.open("https://www.humblebundle.com/".to_string()));
        is_error!(opened.err().expect("offline"), ActionError::Offline);
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        assert_eq!(inner.opens.load(Ordering::SeqCst), 0);
    }
}
