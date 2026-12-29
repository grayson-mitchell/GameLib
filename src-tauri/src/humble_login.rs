//! The shell's implementation of the Humble login window seam (Phase 94, plan 27, D-18, D-24).
//!
//! The sign-in watch, the CSRF backfill and the disconnect wipe live in `gamelib_humble::user` and drive
//! the login window through `gamelib_humble::ctx::LoginWindow`. This is that seam over the existing
//! `humble_login_*` ops (`login_window/humble_open.rs`, `humble_cookies.rs`, `humble_reveal.rs`): each call
//! builds the op's own argument list, runs the op on the blocking pool (the ops wait on page-load and
//! cookie-store replies delivered on the main thread, so they must never run there), and parses the op's
//! answer into the seam's type.
//!
//! What this file adds to those ops, and nothing else:
//!
//! - The arguments are the ops' own positional JSON values, validated by the ops' own `from_args`, so a
//!   call from the crate passes exactly the checks the TypeScript's did.
//! - Every error string collapses to a fixed word (`no-window`, `bad-args`, `timeout`, `failed`): a
//!   window label, an engine error text and a webview message never reach the crate (T-94-53).
//! - Cookie reads are the ops' own: the jar is read through the webview's cookie store with the poll
//!   direction (`humble_login_cookies`) or the census direction (`humble_login_cookies_for_domain`). A
//!   cookie value passes through the answer type and nowhere else: nothing here logs.
//!
//! The ops write their own `[shell]` lines to `gamelib.log` and never a cookie.

use super::*;

use serde_json::json;

use gamelib_humble::ctx::{
    CookieRead, LoginCookie, LoginFuture, LoginWindow, LoginWindowError, NavEvent,
    StorageClearReport, StorageCount,
};

/// The shell's login window: the `humble_login_*` ops over the app handle.
pub(crate) struct ShellLoginWindow {
    app: AppHandle,
}

impl ShellLoginWindow {
    pub(crate) fn new(app: AppHandle) -> ShellLoginWindow {
        ShellLoginWindow { app }
    }
}

/// One op's error text as a fixed word. Everything after the op's own category is dropped.
pub(crate) fn error_word(text: &str) -> &'static str {
    if text.contains(":no-window") {
        "no-window"
    } else if text.contains(":bad-args") {
        "bad-args"
    } else if text.contains(":timeout") {
        "timeout"
    } else if text.contains(":no-main-thread") {
        "no-main-thread"
    } else {
        "failed"
    }
}

/// Runs `op` on the blocking pool and parses its answer. A panicked or dropped task is `failed`.
fn run<T: Send + 'static>(
    app: &AppHandle,
    op: impl FnOnce(&AppHandle) -> Result<Value, String> + Send + 'static,
    parse: fn(&Value) -> Option<T>,
) -> LoginFuture<T> {
    let app = app.clone();
    Box::pin(async move {
        let answer = tauri::async_runtime::spawn_blocking(move || op(&app))
            .await
            .map_err(|_| LoginWindowError("failed"))?
            .map_err(|text| LoginWindowError(error_word(&text)))?;
        parse(&answer).ok_or(LoginWindowError("malformed"))
    })
}

/// The window label `humble_login_open` answers.
pub(crate) fn parse_label(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

/// `{ total, matched: [{ name, domain, value }] }`.
pub(crate) fn parse_read(value: &Value) -> Option<CookieRead> {
    let total = value.get("total")?.as_u64()?;
    let matched = value
        .get("matched")?
        .as_array()?
        .iter()
        .map(|cookie| {
            Some(LoginCookie {
                name: cookie.get("name")?.as_str()?.to_string(),
                domain: cookie
                    .get("domain")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                value: cookie
                    .get("value")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(CookieRead { total, matched })
}

/// The drained navigation events: `[{ event: "started" | "finished" | "closed" | "refused", url }]`. An event word
/// this layer does not know is skipped (a page-title event, say), never an error.
pub(crate) fn parse_events(value: &Value) -> Option<Vec<NavEvent>> {
    Some(
        value
            .as_array()?
            .iter()
            .filter_map(|event| match event.get("event")?.as_str()? {
                "started" => Some(NavEvent::Started),
                "finished" => Some(NavEvent::Finished),
                "closed" => Some(NavEvent::Closed),
                "refused" => Some(NavEvent::Refused),
                _ => None,
            })
            .collect(),
    )
}

/// The close op's `true` (closed) or `false` (already gone).
pub(crate) fn parse_bool(value: &Value) -> Option<bool> {
    value.as_bool()
}

/// The clear-cookies op's count of deleted cookies.
pub(crate) fn parse_count_of_deleted(value: &Value) -> Option<u64> {
    value.as_u64()
}

fn parse_storage_count(value: &Value) -> Option<StorageCount> {
    match value {
        Value::Number(n) => Some(StorageCount::Count(n.as_u64()?)),
        Value::String(s) if s == "unsupported" => Some(StorageCount::Unsupported),
        _ => None,
    }
}

/// The clear-storage op's `{ localStorage, sessionStorage, indexedDB, caches, serviceWorkers }`, each a
/// count or `"unsupported"`.
pub(crate) fn parse_storage(value: &Value) -> Option<StorageClearReport> {
    Some(StorageClearReport {
        local_storage: parse_storage_count(value.get("localStorage")?)?,
        session_storage: parse_storage_count(value.get("sessionStorage")?)?,
        indexed_db: parse_storage_count(value.get("indexedDB")?)?,
        caches: parse_storage_count(value.get("caches")?)?,
        service_workers: parse_storage_count(value.get("serviceWorkers")?)?,
    })
}

impl LoginWindow for ShellLoginWindow {
    fn open(&self, url: String, visible: bool, user_agent: String) -> LoginFuture<String> {
        run(
            &self.app,
            move |app| {
                let args = [json!(url), json!(visible), json!(user_agent)];
                crate::login_window::rpc_humble_login_open(&args, app)
            },
            parse_label,
        )
    }

    fn cookies(&self, label: String, host: String, names: Vec<String>) -> LoginFuture<CookieRead> {
        run(
            &self.app,
            move |app| {
                let args = [json!(label), json!(host), json!(names)];
                crate::login_window::rpc_humble_login_cookies(&args, app)
            },
            parse_read,
        )
    }

    fn cookies_for_domain(
        &self,
        label: String,
        domain: String,
        names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        run(
            &self.app,
            move |app| {
                let args = [json!(label), json!(domain), json!(names)];
                crate::login_window::rpc_humble_login_cookies_for_domain(&args, app)
            },
            parse_read,
        )
    }

    fn take_events(&self, label: String) -> LoginFuture<Vec<NavEvent>> {
        run(
            &self.app,
            move |_| crate::login_window::rpc_humble_login_take_events(&[json!(label)]),
            parse_events,
        )
    }

    fn close(&self, label: String) -> LoginFuture<bool> {
        run(
            &self.app,
            move |app| crate::login_window::rpc_humble_login_close(&[json!(label)], app),
            parse_bool,
        )
    }

    fn clear_cookies(&self, label: String, domain: String) -> LoginFuture<u64> {
        run(
            &self.app,
            move |app| {
                crate::login_window::rpc_humble_login_clear_cookies(
                    &[json!(label), json!(domain)],
                    app,
                )
            },
            parse_count_of_deleted,
        )
    }

    fn clear_storage(&self, origin: String, user_agent: String) -> LoginFuture<StorageClearReport> {
        run(
            &self.app,
            move |app| {
                crate::login_window::rpc_humble_login_clear_storage(
                    &[json!(origin), json!(user_agent)],
                    app,
                )
            },
            parse_storage,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_text_collapses_to_a_fixed_word_with_no_label_in_it() {
        assert_eq!(
            error_word("humble_login:no-window:humble-login-7"),
            "no-window"
        );
        assert_eq!(error_word("humble_login_open:bad-args"), "bad-args");
        assert_eq!(error_word("humble_login_clear_storage:timeout"), "timeout");
        assert_eq!(
            error_word("humble_login_clear_storage:window:engine said secret"),
            "failed"
        );
        assert_eq!(error_word("anything else"), "failed");
    }

    #[test]
    fn a_cookie_read_parses_its_total_and_its_matches() {
        let read = parse_read(&json!({
            "total": 3,
            "matched": [
                { "name": "ory_session_x", "domain": ".humblebundle.com", "value": "v1" },
                { "name": "csrf_cookie", "domain": "www.humblebundle.com", "value": "" },
            ],
        }))
        .expect("a read");
        assert_eq!(read.total, 3);
        assert_eq!(read.matched.len(), 2);
        assert_eq!(read.matched[0].name, "ory_session_x");
        assert_eq!(read.matched[0].domain.as_deref(), Some(".humblebundle.com"));
        // A malformed read is no read: never a guess at a total.
        assert!(parse_read(&json!({ "matched": [] })).is_none());
        assert!(parse_read(&json!({ "total": 1, "matched": [{ "value": "v" }] })).is_none());
    }

    #[test]
    fn navigation_events_keep_their_order_and_skip_words_they_do_not_know() {
        let events = parse_events(&json!([
            { "event": "started", "url": "https://a" },
            { "event": "title", "url": "" },
            { "event": "finished", "url": "https://b" },
            { "event": "closed", "url": "" },
            { "event": "refused", "url": "" },
        ]))
        .expect("events");
        assert_eq!(
            events,
            vec![
                NavEvent::Started,
                NavEvent::Finished,
                NavEvent::Closed,
                NavEvent::Refused
            ]
        );
        assert_eq!(parse_events(&json!([])).expect("none"), vec![]);
        assert!(parse_events(&json!("nope")).is_none());
    }

    #[test]
    fn a_storage_report_is_five_counts_or_unsupported_words() {
        let report = parse_storage(&json!({
            "localStorage": 2,
            "sessionStorage": "unsupported",
            "indexedDB": 0,
            "caches": 1,
            "serviceWorkers": "unsupported",
        }))
        .expect("a report");
        assert_eq!(report.local_storage.text(), "2");
        assert_eq!(report.session_storage.text(), "unsupported");
        assert!(parse_storage(&json!({ "localStorage": 2 })).is_none());
        assert!(parse_storage(&json!({
            "localStorage": "many",
            "sessionStorage": 0,
            "indexedDB": 0,
            "caches": 0,
            "serviceWorkers": 0,
        }))
        .is_none());
    }

    #[test]
    fn the_scalar_answers_parse_or_are_refused() {
        assert_eq!(
            parse_label(&json!("humble-login-1")).as_deref(),
            Some("humble-login-1")
        );
        assert!(parse_label(&json!(4)).is_none());
        assert_eq!(parse_bool(&json!(false)), Some(false));
        assert_eq!(parse_count_of_deleted(&json!(23)), Some(23));
        assert!(parse_count_of_deleted(&json!("x")).is_none());
    }
}
