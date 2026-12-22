//! A recorded case served as a [`HumbleActionTransport`], for the golden tests (feature `testing`).
//!
//! One recorded case (the 94-06 recorder's `exchanges.json`) holds both kinds of request the TypeScript
//! made: the GETs and the Next-Action POSTs. [`split_recorded`] partitions it by whether the request
//! carries `next-action` and returns the pair: a [`Replay`] for the GETs (the `Http` seam) and an
//! [`ActionReplay`] for the posts (the action seam). Both share one consumption log, so the case's
//! global order is pinned across the two seams.
//!
//! `ActionReplay` pins each post to its recorded twin, but only on what the page script controls:
//!
//! - the path and the decoded query pairs;
//! - each header the shell's allowlist admits (`accept`, `content-type` for a text body,
//!   `next-action`, `next-router-state-tree`, `next-url`), both ways (the REDACTED rule as in
//!   [`Replay`]); a header outside the allowlist is drift too;
//! - the referrer against the recorded `Referer`'s path and query;
//! - the body: a text body equal, or the multipart names and values in order.
//!
//! The engine owns the cookie, the origin, the user agent, the multipart boundary and the transport
//! headers, so none of those is pinned. A recorded 3xx answers as the opaque redirect a page script
//! sees under `redirect: manual` (status 0, an empty body); a `networkError` exchange answers
//! [`ActionError::FetchFailed`]. Every open page URL is recorded, opens and closes are counted, and
//! [`ActionReplay::finish`] fails on drift, an unused post or a session left open.
//!
//! A failure message names the post and what differs WITHOUT printing a value (a path, a referrer or a
//! body can hold a gamekey). The first failure is sticky.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use url::Url;

use super::{
    ActionBody, ActionError, ActionFuture, ActionOpened, ActionPost, ActionRedirect, ActionReply,
    ActionReplyKind, HumbleActionTransport,
};
use crate::http::replay::{
    header, load_exchanges, normalised_header_value, parts_match, path_matches, query_matches,
    shown_path, split_target, wild_eq, Exchange, OrderLog, Part,
};
use crate::http::Replay;

/// The request headers the shell's allowlist admits. Lowercase.
const ALLOWED_HEADERS: [&str; 5] = [
    "accept",
    "content-type",
    "next-action",
    "next-router-state-tree",
    "next-url",
];

/// Splits one recorded case between the two seams: the requests carrying `next-action` go to the
/// [`ActionReplay`], everything else to the [`Replay`], with the case's global order pinned through one
/// shared consumption log.
pub fn split_recorded(dir: &Path) -> Result<(Replay, ActionReplay), String> {
    let mut exchanges = load_exchanges(dir)?;
    map_order_page_address(&mut exchanges);
    let order = Arc::new(OrderLog::new(&exchanges));
    let (posts, gets): (Vec<Exchange>, Vec<Exchange>) = exchanges
        .into_iter()
        .partition(|e| header(&e.headers, "next-action").is_some());
    Ok((
        Replay::from_exchanges(gets, Some(order.clone())),
        ActionReplay::from_exchanges(posts, Some(order)),
    ))
}

/// The recorded address of a key's order page, as the TypeScript's mocks built it.
const RECORDED_ORDER_PAGE: &str = "/home/library/REDACTED";
/// The address the operator's browser really used (the 94-10 HAR), which 94-26 builds: a `content`
/// segment, then the id.
const REAL_ORDER_PAGE: &str = "/home/library/content/REDACTED";

/// Maps the order-page address the TypeScript recorded (`/home/library/<gamekey>`) to the real one
/// (`/home/library/content/<id>`), in the request path and in the `Referer` a post presents. The goldens
/// were recorded against a mock that took the TypeScript's address; the Rust reveal builds the real one
/// (`adapter::redeem::key_page_path`), and every other part of a recorded exchange still pins it. An
/// address already in the real shape (the HAR's) is left as it is.
fn map_order_page_address(exchanges: &mut [Exchange]) {
    for exchange in exchanges {
        if exchange.path == RECORDED_ORDER_PAGE {
            exchange.path = REAL_ORDER_PAGE.to_string();
        }
        for (name, value) in &mut exchange.headers {
            if name.eq_ignore_ascii_case("referer") {
                if let Some(head) = value.strip_suffix(RECORDED_ORDER_PAGE) {
                    *value = format!("{head}{REAL_ORDER_PAGE}");
                }
            }
        }
    }
}

#[derive(Default)]
struct State {
    exchanges: Vec<Exchange>,
    ts_only_ids: Vec<String>,
    failures: Vec<String>,
    reports: Vec<String>,
    order: Option<Arc<OrderLog>>,
    /// A capture a browser recorded: its own router-state tree, part `0` and extra headers are
    /// reported, not failed.
    browser_capture: bool,
    /// The part `0` every library page post must carry (98.5-31: the initial state), when set. The
    /// TypeScript's recordings carry the previous page's result row there for page 2 on; the post's own
    /// part `0` is pinned to this text instead, and every other part still to its recording.
    library_part_zero: Option<String>,
    open_sessions: Vec<String>,
    opened_urls: Vec<String>,
    scripted_opens: VecDeque<ActionError>,
    /// Library pages whose next posts never answer: `(page, posts still to hang)`.
    hangs: Vec<(u32, usize)>,
    /// Every post made in an open session, as its library page (`0` when it names none), hung or served.
    post_pages: Vec<u32>,
    opens: usize,
    closes: usize,
    next_session: usize,
}

/// Serves recorded server-action posts and pins each to its recorded twin.
pub struct ActionReplay {
    state: Mutex<State>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

impl ActionReplay {
    fn from_exchanges(exchanges: Vec<Exchange>, order: Option<Arc<OrderLog>>) -> ActionReplay {
        ActionReplay {
            state: Mutex::new(State {
                exchanges,
                order,
                ..State::default()
            }),
        }
    }

    /// A replay with no recorded post (a case that makes none, or a test of the GETs alone).
    pub fn none() -> ActionReplay {
        ActionReplay::from_exchanges(Vec::new(), None)
    }

    /// Lists posts (by id) that TS makes and Rust will not, besides any flagged `tsOnly`.
    pub fn with_ts_only(self, ids: &[&str]) -> ActionReplay {
        lock(&self.state)
            .ts_only_ids
            .extend(ids.iter().map(|i| (*i).to_string()));
        self
    }

    /// For a capture a browser recorded (the HAR): what only the browser controls (the router-state
    /// tree, the root part `0`, a header the TypeScript does not send) is listed in
    /// [`ActionReplay::reports`] instead of failing the post.
    pub fn browser_capture(self) -> ActionReplay {
        lock(&self.state).browser_capture = true;
        self
    }

    /// For the recordings of the TypeScript's library syncs (98.5-31, `98.5-HUMBLE-EVIDENCE-2.md`, class
    /// `state`): a library page post (one with a `_1_page` part) must carry `root` as its part `0`, whatever
    /// the recording carried there (the previous page's result row, which the live site answers with a
    /// 500). Every other part, header and the address stay pinned to the recording.
    pub fn with_library_part_zero(self, root: &str) -> ActionReplay {
        lock(&self.state).library_part_zero = Some(root.to_string());
        self
    }

    /// The next [`HumbleActionTransport::open`] answers `error` (no session is created).
    pub fn script_open(&self, error: ActionError) {
        lock(&self.state).scripted_opens.push_back(error);
    }

    /// The next `times` posts of library page `page` never answer: the post's future stays pending
    /// until it is dropped (a page that hangs). [`ActionReplay::finish`] fails when a scripted hang was
    /// never reached, so a test cannot pass over a hang it forgot to cause.
    pub fn script_hang(&self, page: u32, times: usize) {
        lock(&self.state).hangs.push((page, times));
    }

    /// How many posts (hung or served) named library page `page`.
    pub fn posts_of_page(&self, page: u32) -> usize {
        lock(&self.state)
            .post_pages
            .iter()
            .filter(|p| **p == page)
            .count()
    }

    /// The page URLs opened so far, in order.
    pub fn opened_urls(&self) -> Vec<String> {
        lock(&self.state).opened_urls.clone()
    }

    /// Sessions opened (an open that answered an error is not counted).
    pub fn opens(&self) -> usize {
        lock(&self.state).opens
    }

    /// Sessions closed (a close of a session that was not open is not counted).
    pub fn closes(&self) -> usize {
        lock(&self.state).closes
    }

    /// How many posts the case holds.
    pub fn exchange_count(&self) -> usize {
        lock(&self.state).exchanges.len()
    }

    /// Differences a browser capture is allowed to have (see [`ActionReplay::browser_capture`]), as
    /// text without a value.
    pub fn reports(&self) -> Vec<String> {
        lock(&self.state).reports.clone()
    }

    /// Fails on any post that did not match its recorded twin, on any recorded post never made unless
    /// it is TS-only, and on a session left open.
    pub fn finish(&self) -> Result<(), String> {
        let st = lock(&self.state);
        let mut problems = st.failures.clone();
        let left: Vec<&str> = st
            .exchanges
            .iter()
            .filter(|e| !e.consumed && !e.ts_only && !st.ts_only_ids.contains(&e.id))
            .map(|e| e.id.as_str())
            .collect();
        if !left.is_empty() {
            problems.push(format!("unconsumed recorded post(s): {}", left.join(", ")));
        }
        let hung_left: usize = st.hangs.iter().map(|(_, left)| *left).sum();
        if hung_left > 0 {
            problems.push(format!("{hung_left} scripted hang(s) never reached"));
        }
        if st.opens != st.closes {
            problems.push(format!(
                "{} session(s) opened and {} closed",
                st.opens, st.closes
            ));
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join("\n"))
        }
    }

    /// Records the post and says whether it is one a scripted hang swallows.
    fn take_hang(&self, post: &ActionPost) -> bool {
        let mut st = lock(&self.state);
        if !st.open_sessions.contains(&post.session_id) {
            return false;
        }
        let page = match &post.body {
            ActionBody::Multipart(parts) => parts
                .iter()
                .find(|(name, _)| name == "_1_page")
                .and_then(|(_, value)| value.parse::<u32>().ok())
                .unwrap_or(0),
            ActionBody::Text(_) => 0,
        };
        st.post_pages.push(page);
        match st
            .hangs
            .iter_mut()
            .find(|(p, left)| *p == page && *left > 0)
        {
            Some((_, left)) => {
                *left -= 1;
                true
            }
            None => false,
        }
    }

    fn serve_post(&self, post: ActionPost) -> Result<ActionReply, ActionError> {
        let mut st = lock(&self.state);
        if !st.open_sessions.contains(&post.session_id) {
            return Err(ActionError::NoSession);
        }
        let Ok((path, wanted)) = split_target(&post.path) else {
            st.failures
                .push("replay: the post path is not a path".to_string());
            return Err(ActionError::Refused("path"));
        };
        let name = format!("POST {}", shown_path(&path));
        let fail = |st: &mut State, message: String| {
            st.failures.push(message);
            Err(ActionError::FetchFailed)
        };
        let free = |e: &Exchange| !e.consumed && e.method == "POST" && path_matches(&e.path, &path);
        let twin = |e: &Exchange| free(e) && query_matches(&e.query, &wanted);
        let index = st
            .exchanges
            .iter()
            .position(twin)
            .or_else(|| st.exchanges.iter().position(free));
        let Some(index) = index else {
            return fail(&mut st, format!("replay: unmatched post: {name}"));
        };
        if let Some(order) = st.order.clone() {
            if let Err(why) = order.check(st.exchanges[index].global) {
                return fail(&mut st, format!("replay: post {name} is {why}"));
            }
        }
        let (diffs, reports) = differences(
            &st.exchanges[index],
            &post,
            &wanted,
            st.browser_capture,
            st.library_part_zero.as_deref(),
        );
        st.reports.extend(reports);
        if !diffs.is_empty() {
            let message = format!(
                "replay: post {name} differs from exchange {}: {}",
                st.exchanges[index].id,
                diffs.join("; ")
            );
            return fail(&mut st, message);
        }
        let order = st.order.clone();
        let exchange = &mut st.exchanges[index];
        exchange.consumed = true;
        if let Some(order) = order {
            order.consume(exchange.global);
        }
        if exchange.network_error {
            return Err(ActionError::FetchFailed);
        }
        if (300..400).contains(&exchange.status) && post.redirect == ActionRedirect::Manual {
            return Ok(ActionReply {
                status: 0,
                body: String::new(),
                content_type: None,
                redirected: false,
                kind: ActionReplyKind::OpaqueRedirect,
            });
        }
        Ok(ActionReply {
            status: exchange.status,
            body: String::from_utf8_lossy(&exchange.response_body).into_owned(),
            content_type: header(&exchange.response_headers, "content-type").map(str::to_string),
            redirected: false,
            kind: ActionReplyKind::Basic,
        })
    }
}

impl HumbleActionTransport for ActionReplay {
    fn open(&self, page_url: String) -> ActionFuture<'_, ActionOpened> {
        Box::pin(async move {
            let mut st = lock(&self.state);
            st.opened_urls.push(page_url);
            if let Some(error) = st.scripted_opens.pop_front() {
                return Err(error);
            }
            st.next_session += 1;
            let session_id = format!("replay-session-{}", st.next_session);
            st.open_sessions.push(session_id.clone());
            st.opens += 1;
            Ok(ActionOpened { session_id })
        })
    }

    fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply> {
        if self.take_hang(&post) {
            return Box::pin(std::future::pending());
        }
        Box::pin(async move { self.serve_post(post) })
    }

    fn close(&self, session_id: &str) -> bool {
        let mut st = lock(&self.state);
        match st.open_sessions.iter().position(|s| s == session_id) {
            Some(at) => {
                st.open_sessions.remove(at);
                st.closes += 1;
                true
            }
            None => false,
        }
    }
}

// ------------------------------------------------------------------------------------------------
// Matching
// ------------------------------------------------------------------------------------------------

/// The path and decoded query pairs of a recorded `Referer` (an absolute URL).
fn referer_target(referer: &str) -> Option<(String, Vec<(String, String)>)> {
    let url = Url::parse(referer).ok()?;
    Some((
        url.path().to_string(),
        url.query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect(),
    ))
}

fn text_parts(parts: &[(String, String)]) -> Vec<Part> {
    parts
        .iter()
        .map(|(name, value)| Part {
            name: name.clone(),
            filename: None,
            value: Some(value.clone()),
        })
        .collect()
}

/// `(differences, reports)`. A report is a difference a browser capture is allowed to have.
fn differences(
    exchange: &Exchange,
    post: &ActionPost,
    wanted: &[(String, String)],
    browser_capture: bool,
    library_part_zero: Option<&str>,
) -> (Vec<String>, Vec<String>) {
    let mut diffs = Vec::new();
    let mut reports = Vec::new();

    if !query_matches(&exchange.query, wanted) {
        if exchange.query.len() == wanted.len() {
            diffs.push("a query pair differs".to_string());
        } else {
            diffs.push(format!(
                "query has {} pair(s), recorded {}",
                wanted.len(),
                exchange.query.len()
            ));
        }
    }

    // A header outside the shell's allowlist would be refused by the shell.
    for (name, _) in &post.headers {
        if name.as_str() != name.to_ascii_lowercase() || !ALLOWED_HEADERS.contains(&name.as_str()) {
            diffs.push("a post header is not one the shell admits".to_string());
        }
    }

    let is_text = matches!(post.body, ActionBody::Text(_));
    for name in ALLOWED_HEADERS {
        // The multipart content type names the engine's boundary: the engine owns it.
        if name == "content-type" && !is_text {
            continue;
        }
        let recorded = header(&exchange.headers, name).map(normalised_header_value);
        let got = header(&post.headers, name).map(normalised_header_value);
        let same = match (&recorded, &got) {
            (None, None) => true,
            (Some(r), Some(g)) => wild_eq(r, g),
            _ => false,
        };
        if same {
            continue;
        }
        // What only the browser decides: its own router-state tree, and a header the TypeScript
        // does not send.
        let browser_only = browser_capture
            && (name == "next-router-state-tree" || (recorded.is_some() && got.is_none()));
        if browser_only {
            reports.push(format!("header {name} differs from the browser's"));
        } else {
            diffs.push(format!("header {name} differs"));
        }
    }

    // The referrer is a path and query; the recorded Referer is an absolute URL.
    let recorded_referer = header(&exchange.headers, "referer").and_then(referer_target);
    let referrer_same = match (&recorded_referer, &post.referrer) {
        (None, None) => true,
        (Some((path, query)), Some(got)) => match split_target(got) {
            Ok((got_path, got_query)) => {
                path_matches(path, &got_path) && query_matches(query, &got_query)
            }
            Err(_) => false,
        },
        _ => false,
    };
    if !referrer_same {
        if browser_capture {
            reports.push("the referrer differs from the browser's".to_string());
        } else {
            diffs.push("the referrer differs".to_string());
        }
    }

    match (&exchange.multipart, &post.body) {
        (Some(recorded), ActionBody::Multipart(parts)) => {
            let got = text_parts(parts);
            if browser_capture {
                // The names and every `_1_*` value are pinned; the root part `0` carries the
                // previous state, which the browser's re-encoding decides.
                let mask = |list: &[Part]| -> Vec<Part> {
                    list.iter()
                        .map(|p| Part {
                            value: if p.name == "0" { None } else { p.value.clone() },
                            ..p.clone()
                        })
                        .collect()
                };
                let masked_got: Vec<Part> = mask(&got);
                if let Err(why) = parts_match(&mask(recorded), &masked_got) {
                    diffs.push(why);
                }
                let root = |list: &[Part]| {
                    list.iter()
                        .find(|p| p.name == "0")
                        .and_then(|p| p.value.clone())
                };
                let same_root = match (root(recorded), root(&got)) {
                    (Some(r), Some(g)) => wild_eq(&r, &g),
                    (None, None) => true,
                    _ => false,
                };
                if !same_root {
                    reports.push("part 0 differs from the browser's".to_string());
                }
            } else if let (Some(root), true) =
                (library_part_zero, got.iter().any(|p| p.name == "_1_page"))
            {
                // Part `0` is pinned below; the request id is not: the recordings' replies carry no
                // `requestId`, so the TypeScript posted `1` on every page, where this app counts up
                // as the browser's HAR does (`recorded/real/har`).
                let mask = |list: &[Part]| -> Vec<Part> {
                    list.iter()
                        .map(|p| Part {
                            value: if p.name == "0" || p.name == "_1_requestId" {
                                None
                            } else {
                                p.value.clone()
                            },
                            ..p.clone()
                        })
                        .collect()
                };
                if let Err(why) = parts_match(&mask(recorded), &mask(&got)) {
                    diffs.push(why);
                }
                let ours = got
                    .iter()
                    .find(|p| p.name == "0")
                    .and_then(|p| p.value.as_deref());
                if ours != Some(root) {
                    diffs.push("part 0 is not the initial state".to_string());
                }
            } else if let Err(why) = parts_match(recorded, &got) {
                diffs.push(why);
            }
        }
        (None, ActionBody::Text(text)) => {
            let same = match &exchange.body {
                Some(recorded) => wild_eq(recorded, text),
                None => text.is_empty(),
            };
            if !same {
                diffs.push(format!(
                    "body differs (recorded {} byte(s), got {})",
                    exchange.body.as_ref().map_or(0, String::len),
                    text.len()
                ));
            }
        }
        (Some(_), ActionBody::Text(_)) => {
            diffs.push("the post has a text body, the recording a multipart one".to_string());
        }
        (None, ActionBody::Multipart(_)) => {
            diffs.push("the post has a multipart body, the recording a text one".to_string());
        }
    }
    (diffs, reports)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASE: &str = r#"[
      {"id":1,"request":{"method":"GET","target":"/home/library","headers":[["Cookie","a=REDACTED"]]},
       "response":{"status":200,"headers":[]}},
      {"id":2,"request":{"method":"POST","target":"/home/library?page=2",
        "headers":[["Accept","text/x-component"],["Next-Action","aaaa"],["Referer","https://www.humblebundle.com/home/library?page=2"],
                   ["content-type","multipart/form-data; boundary=<BOUNDARY>"]],
        "multipart":[{"name":"_1_page","value":"2"},{"name":"0","value":"[\"REDACTED\"]"}]},
       "response":{"status":307,"headers":[["location","/elsewhere"]]}}
    ]"#;

    /// The case with its GET marked TS-only, so a post may be made without requesting it first.
    fn case_without_the_get(dir: &Path) -> (Replay, ActionReplay) {
        case(
            dir,
            &CASE.replacen("\"id\":1,", "\"id\":1,\"tsOnly\":true,", 1),
        )
    }

    fn case(dir: &Path, text: &str) -> (Replay, ActionReplay) {
        std::fs::write(dir.join("exchanges.json"), text).unwrap();
        split_recorded(dir).expect("the case loads")
    }

    fn post(session: &str, parts: Vec<(&str, &str)>, redirect: ActionRedirect) -> ActionPost {
        ActionPost {
            session_id: session.to_string(),
            path: "/home/library?page=2".to_string(),
            headers: vec![
                ("accept".to_string(), "text/x-component".to_string()),
                ("next-action".to_string(), "aaaa".to_string()),
            ],
            body: ActionBody::Multipart(
                parts
                    .into_iter()
                    .map(|(n, v)| (n.to_string(), v.to_string()))
                    .collect(),
            ),
            referrer: Some("/home/library?page=2".to_string()),
            redirect,
        }
    }

    /// 98.5-31: with the library part `0` pinned, a page post carrying it matches a recording that
    /// holds the previous page's row there (and any request id), one carrying anything else does not.
    #[tokio::test]
    async fn a_pinned_library_part_zero_replaces_the_recorded_previous_state() {
        for (root, request_id, fails) in [("[\"INITIAL\"]", "9", false), ("[\"GK\"]", "1", true)] {
            let dir = tempfile::tempdir().unwrap();
            let text = CASE
                .replacen("\"id\":1,", "\"id\":1,\"tsOnly\":true,", 1)
                .replacen(
                    "{\"name\":\"_1_page\"",
                    "{\"name\":\"_1_requestId\",\"value\":\"1\"},{\"name\":\"_1_page\"",
                    1,
                );
            let (_gets, action) = case(dir.path(), &text);
            let action = action.with_library_part_zero("[\"INITIAL\"]");
            let opened = action.open("https://www.humblebundle.com/home/library".to_string());
            let session = opened.await.ok().expect("opens").session_id;
            let reply = action
                .post(post(
                    &session,
                    vec![("_1_requestId", request_id), ("_1_page", "2"), ("0", root)],
                    ActionRedirect::Manual,
                ))
                .await;
            assert_eq!(reply.is_err(), fails, "part 0 {root}");
        }
    }

    #[tokio::test]
    async fn a_matching_post_is_served_as_an_opaque_redirect_under_manual_redirect() {
        let dir = tempfile::tempdir().unwrap();
        let (_gets, action) = case_without_the_get(dir.path());
        let opened = action.open("https://www.humblebundle.com/home/library".to_string());
        let session = opened.await.ok().expect("opens").session_id;
        let reply = action
            .post(post(
                &session,
                vec![("_1_page", "2"), ("0", "[\"GK\"]")],
                ActionRedirect::Manual,
            ))
            .await
            .ok()
            .expect("the twin answers");
        assert_eq!(reply.status, 0);
        assert!(reply.kind == ActionReplyKind::OpaqueRedirect);
        assert!(reply.body.is_empty());
        assert!(action.close(&session));
        assert!(!action.close(&session), "close is idempotent");
        assert_eq!((action.opens(), action.closes()), (1, 1));
        assert_eq!(
            action.opened_urls(),
            ["https://www.humblebundle.com/home/library"]
        );
    }

    #[tokio::test]
    async fn a_post_with_a_wrong_field_order_or_header_fails_without_a_value() {
        let dir = tempfile::tempdir().unwrap();
        let (_gets, action) = case_without_the_get(dir.path());
        let session = action
            .open("https://www.humblebundle.com/home/library".to_string())
            .await
            .ok()
            .expect("opens")
            .session_id;
        let outcome = action
            .post(post(
                &session,
                vec![("0", "[\"GKSECRET\"]"), ("_1_page", "2")],
                ActionRedirect::Manual,
            ))
            .await;
        assert!(outcome.is_err());
        let finished = action.finish().unwrap_err();
        assert!(finished.contains("multipart field 0"), "{finished}");
        assert!(!finished.contains("GKSECRET"), "{finished}");
    }

    #[tokio::test]
    async fn a_post_before_its_recorded_predecessor_is_out_of_order() {
        let dir = tempfile::tempdir().unwrap();
        let (gets, action) = case(dir.path(), CASE);
        let session = action
            .open("https://www.humblebundle.com/home/library".to_string())
            .await
            .ok()
            .expect("opens")
            .session_id;
        // The recorded GET (exchange 1) has not been requested yet.
        let outcome = action
            .post(post(
                &session,
                vec![("_1_page", "2"), ("0", "[\"GK\"]")],
                ActionRedirect::Manual,
            ))
            .await;
        assert!(outcome.is_err());
        let finished = action.finish().unwrap_err();
        assert!(finished.contains("out of order"), "{finished}");
        // And the GET replay still reports its own exchange as unconsumed.
        assert!(gets.finish().unwrap_err().contains("unconsumed"));
    }

    #[tokio::test]
    async fn a_session_left_open_or_a_scripted_open_error_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let (gets, action) = case(dir.path(), CASE);
        action.script_open(ActionError::Redirected {
            host: "auth.humblebundle.com".to_string(),
        });
        let first = action
            .open("https://www.humblebundle.com/home/library".to_string())
            .await;
        assert!(matches!(first, Err(ActionError::Redirected { .. })));
        assert_eq!(action.opens(), 0);
        // One session opened and never closed.
        let _session = action
            .open("https://www.humblebundle.com/home/library".to_string())
            .await
            .ok()
            .expect("opens");
        let finished = action.finish().unwrap_err();
        assert!(
            finished.contains("1 session(s) opened and 0 closed"),
            "{finished}"
        );
        drop(gets);
    }

    #[tokio::test]
    async fn a_post_on_a_closed_session_has_no_session() {
        let dir = tempfile::tempdir().unwrap();
        let (_gets, action) = case_without_the_get(dir.path());
        let outcome = action
            .post(post("never-opened", vec![], ActionRedirect::Manual))
            .await;
        assert!(matches!(outcome, Err(ActionError::NoSession)));
    }
}
