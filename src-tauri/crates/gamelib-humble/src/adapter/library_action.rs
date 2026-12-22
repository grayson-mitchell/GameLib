//! The library server action (`filterUserLibrary`, the paged run in `getLibraryOrders` and
//! `postLibraryAction` in `adapter.ts`), posted through the action transport.
//!
//! Debug `humble-library-cloudflare-403`: Cloudflare blocks every Next-Action POST from a non-browser
//! stack, so no page travels on reqwest. A run opens ONE action session on `/home/library` (after any
//! discovery GETs, before the first post), posts every page in it, reuses it when a stale id is
//! re-discovered, and closes it on every path through [`ActionSessionGuard`].
//!
//! The caller headers are only the ones the shell's allowlist admits (`accept`, `next-action`,
//! `next-router-state-tree`). The webview owns the cookie, the origin, the referer and the user agent,
//! and sends the session from its shared jar (filled by the login window): a session held only in the
//! Keychain or the dev vault is not sent, and the open then lands on the auth host and reads as signed
//! out ([`ActionError::Redirected`] is session expired).
//!
//! What the webview shows a page script differs from what a Node client saw, and the mapping follows it:
//! a manual redirect is an opaque redirect (the `Location` is hidden), so it is session expired where
//! the TypeScript told the auth host from another one by the `Location` (recorded per case in
//! `golden/adapter/deltas.json`); and a flight result row with `success: false` is never read as a page
//! (`error: "not_authenticated"` is session expired, any other error is a schema error), where the
//! TypeScript would have parsed it as an empty library.

use std::collections::HashSet;

use super::action_ids::{discover_action_id, ActionIdEntry, Discovery, ServerAction};
use super::flight::{
    initial_library_state, item_to_order_detail, js_to_number, mirror_prev_state,
    parse_library_flight, to_json, FlightPage, RowFailure,
};
use super::session::HUMBLE_BASE_URL;
use super::{action_error, gap, js_length, AdapterError, Fetched, ServerCall};
use crate::action::{
    ActionBody, ActionError, ActionPost, ActionRedirect, ActionReply, ActionReplyKind,
    ActionSessionGuard,
};
use crate::ctx::HumbleCtx;
use crate::js_value::{js_number_to_string, JsValue};

pub const LIBRARY_PATH: &str = "/home/library";
pub const LIBRARY_PAGE_SIZE: u32 = 5;
/// Runaway guard: more pages than this is drift, not a library.
pub const HUMBLE_LIBRARY_MAX_PAGES: u32 = 200;
pub const LIBRARY_PAGE_GAP_MS: u64 = 300;

/// The exact tree the browser sends for `/home/library` (captured 2026-11-13; byte-equal in the real
/// capture's four POSTs, `recorded/real/NOTES.md` item 15).
pub const ROUTER_STATE_TREE: &str =
    "%5B%22%22%2C%7B%22children%22%3A%5B%22(default)%22%2C%7B%22children%22%3A%5B%22(account)%22%2C%7B%22children%22%3A%5B%22home%22%2C%7B%22children%22%3A%5B%22library%22%2C%7B%22children%22%3A%5B%22__PAGE__%22%2C%7B%7D%2Cnull%2Cnull%2C0%5D%7D%2Cnull%2Cnull%2C4%5D%7D%2Cnull%2Cnull%2C8%5D%7D%2Cnull%2Cnull%2C8%5D%7D%2Cnull%2Cnull%2C8%5D%7D%2Cnull%2Cnull%2C24%5D";

/// One page's outcome (`ActionOutcome`).
pub enum PageOutcome {
    Ok(FlightPage),
    /// The id changed (a deploy) or the cache was wrong.
    Stale,
    SessionExpired,
    AccessDenied,
    /// A shape: `bytes=<n>` for a body that is not a page, a fixed word otherwise.
    SchemaError(String),
}

/// The action's multipart parts for `page`, in the load-bearing order: the `_1_*` entries first and the
/// root part `0` LAST (with `0` first the server decodes an empty form and silently answers with its
/// defaults, measured live). Part `0` is the action's args `[prevState, "$K1"]`: page 1 passes the
/// client's initial `useActionState` value, page N passes page N-1's result.
pub fn library_parts(page: u32, prev_state: &JsValue) -> Vec<(String, String)> {
    let previous = js_to_number(prev_state.get("requestId"));
    let request_id = if previous.is_finite() { previous } else { 0.0 } + 1.0;
    let fields: [(&str, String); 9] = [
        ("requestId", js_number_to_string(request_id)),
        ("query", String::new()),
        ("sort", "mostRecent".to_string()),
        ("cursor", (LIBRARY_PAGE_SIZE * page).to_string()),
        ("page", page.to_string()),
        ("limit", LIBRARY_PAGE_SIZE.to_string()),
        ("hideRevealed", "false".to_string()),
        ("hideExpired", "false".to_string()),
        ("dateExpires", String::new()),
    ];
    let root = to_json(&JsValue::Array(vec![
        mirror_prev_state(prev_state),
        JsValue::String("$K1".to_string()),
    ]));
    let mut parts: Vec<(String, String)> = fields
        .into_iter()
        .map(|(name, value)| (format!("_1_{name}"), value))
        .collect();
    parts.push(("0".to_string(), root));
    parts
}

/// The page's own address: the server takes the page from the request URL's query string (it echoes it
/// back as `q` in flight row 0), exactly as the browser posts from `/home/library?page=N`.
pub fn page_path(page: u32) -> String {
    if page > 1 {
        format!("{LIBRARY_PATH}?page={page}")
    } else {
        LIBRARY_PATH.to_string()
    }
}

/// The post for one library page (the `postLibraryAction` request, minus what the webview owns).
pub fn library_post(
    session_id: &str,
    action_id: &str,
    page: u32,
    prev_state: &JsValue,
) -> ActionPost {
    let path = page_path(page);
    ActionPost {
        session_id: session_id.to_string(),
        referrer: Some(path.clone()),
        path,
        headers: vec![
            ("accept".to_string(), "text/x-component".to_string()),
            ("next-action".to_string(), action_id.to_string()),
            (
                "next-router-state-tree".to_string(),
                ROUTER_STATE_TREE.to_string(),
            ),
        ],
        body: ActionBody::Multipart(library_parts(page, prev_state)),
        redirect: ActionRedirect::Manual,
    }
}

/// Opens the one action session of a run on `page_path`, stopping at once on shutdown.
pub async fn open_session(
    ctx: &HumbleCtx,
    page_path: &str,
) -> Result<ActionSessionGuard, ActionError> {
    let token = ctx.shutdown.token();
    tokio::select! {
        biased;
        () = token.cancelled() => Err(ActionError::Shutdown),
        opened = ActionSessionGuard::open(ctx.action.clone(), format!("{HUMBLE_BASE_URL}{page_path}")) => opened,
    }
}

/// One post, stopping at once on shutdown.
pub async fn post_in(
    ctx: &HumbleCtx,
    session: &ActionSessionGuard,
    post: ActionPost,
) -> Result<ActionReply, ActionError> {
    let token = ctx.shutdown.token();
    tokio::select! {
        biased;
        () = token.cancelled() => Err(ActionError::Shutdown),
        reply = session.post(post) => reply,
    }
}

/// Whether a failed open or post means the user is signed out: the page landed off `www`, or the page's
/// origin guard refused the post.
pub fn is_signed_out(error: &ActionError) -> bool {
    matches!(
        error,
        ActionError::Redirected { .. } | ActionError::OriginMismatch
    )
}

/// What an answer's status and type say before its body is read, as the webview shows them
/// (`postLibraryAction`'s mapping): `None` when the body is to be read.
pub enum Gate {
    SessionExpired,
    AccessDenied,
    Stale,
}

/// The mapping of a reply that is not a body to read. A 5xx and a reply that never reached a status are
/// the TS's thrown error (`call` names it).
pub fn gate(
    ctx: &HumbleCtx,
    what: &str,
    call: ServerCall,
    reply: &ActionReply,
) -> Result<Option<Gate>, AdapterError> {
    if reply.kind == ActionReplyKind::OpaqueRedirect {
        return Ok(Some(Gate::SessionExpired));
    }
    match reply.status {
        0 => return Err(AdapterError::Action("fetch-failed")),
        401 => return Ok(Some(Gate::SessionExpired)),
        403 | 429 => {
            super::log_denied(ctx, what, reply.status, &reply.body);
            return Ok(Some(Gate::AccessDenied));
        }
        status if (300..400).contains(&status) => return Ok(Some(Gate::SessionExpired)),
        status if status >= 500 => {
            super::log_server_error(
                ctx,
                what,
                status,
                &reply.body,
                call == ServerCall::LibraryAction,
            );
            return Err(AdapterError::Server { call, status });
        }
        404 => return Ok(Some(Gate::Stale)),
        _ => {}
    }
    let component = reply
        .content_type
        .as_deref()
        .is_some_and(|ct| ct.contains("text/x-component"));
    if !component
        || reply
            .body
            .to_ascii_lowercase()
            .contains("server action not found")
    {
        return Ok(Some(Gate::Stale));
    }
    Ok(None)
}

/// [`library_page`], with a failed page named in the log before its error is returned unchanged: the
/// page number and the adapter error's fixed words (a shutdown is not a failure and logs nothing).
async fn library_page_logged(
    ctx: &HumbleCtx,
    session: &ActionSessionGuard,
    action_id: &str,
    page: u32,
    prev_state: &JsValue,
) -> Result<PageOutcome, AdapterError> {
    match library_page(ctx, session, action_id, page, prev_state).await {
        Err(error) if error != AdapterError::Shutdown => {
            ctx.warn(&format!("Humble library: page {page} failed: {error}"));
            // TEMPORARY (98.5-30, removed by 98.5-31): a debug build run with GAMELIB_HUMBLE_PROBE=1 asks
            // the server which previous state a failed page accepts. The error is returned unchanged.
            #[cfg(debug_assertions)]
            if page >= 2 && super::page_probe::is_server_failure(&error) {
                super::page_probe::after_failure(ctx, session, action_id, page, prev_state).await;
            }
            Err(error)
        }
        other => other,
    }
}

/// One library page through the action session (`postLibraryAction`).
pub async fn library_page(
    ctx: &HumbleCtx,
    session: &ActionSessionGuard,
    action_id: &str,
    page: u32,
    prev_state: &JsValue,
) -> Result<PageOutcome, AdapterError> {
    let post = library_post(session.session_id(), action_id, page, prev_state);
    let reply = match post_in(ctx, session, post).await {
        Ok(reply) => reply,
        Err(e) if is_signed_out(&e) => return Ok(PageOutcome::SessionExpired),
        Err(e) => return Err(action_error(&e)),
    };
    match gate(ctx, "library", ServerCall::LibraryAction, &reply)? {
        Some(Gate::SessionExpired) => return Ok(PageOutcome::SessionExpired),
        Some(Gate::AccessDenied) => return Ok(PageOutcome::AccessDenied),
        Some(Gate::Stale) => return Ok(PageOutcome::Stale),
        None => {}
    }
    // TEMPORARY (98.5-30, removed by 98.5-31): page 1's shape, when GAMELIB_HUMBLE_PROBE=1 in a debug build.
    #[cfg(debug_assertions)]
    super::page_probe::observe(ctx, page, &reply.body);
    let Some(parsed) = parse_library_flight(&reply.body) else {
        return Ok(PageOutcome::SchemaError(format!(
            "bytes={}",
            js_length(&reply.body)
        )));
    };
    match parsed.failure {
        Some(RowFailure::NotAuthenticated) => Ok(PageOutcome::SessionExpired),
        Some(RowFailure::Other) => Ok(PageOutcome::SchemaError("action error".to_string())),
        None => Ok(PageOutcome::Ok(parsed)),
    }
}

fn not_found(found: Discovery) -> Option<Fetched<Vec<JsValue>>> {
    match found {
        Discovery::Found(_) => None,
        Discovery::SessionExpired => Some(Fetched::SessionExpired),
        Discovery::AccessDenied => Some(Fetched::AccessDenied),
        Discovery::NotFound => Some(Fetched::SchemaError(Some(
            "action id not found".to_string(),
        ))),
    }
}

/// Fetches the WHOLE Humble library (every page of `filterUserLibrary`) and maps each item to an
/// order-detail-shaped object (`libraryItemToOrderDetail`). All-or-nothing: any failure mid-run
/// discards the partial result so the caller never commits a truncated library.
///
/// Failure mapping: 401, a redirect to the auth host, a page that landed off `www` and the
/// `not_authenticated` reply are session expired; 403 and 429 are access denied; an unrecognised
/// shape or an undiscoverable action id is a schema error; a 5xx and a transport failure are errors,
/// like the TypeScript's throws.
pub async fn get_library_orders(
    ctx: &HumbleCtx,
    cookie: &str,
) -> Result<Fetched<Vec<JsValue>>, AdapterError> {
    let _registrant = ctx.shutdown.register("humble-adapter");
    let cache = &ctx.action_ids;
    let mut reused_cached = false;
    let mut action: ActionIdEntry = match cache.get(ServerAction::Library) {
        Some(entry) => {
            reused_cached = true;
            ctx.info("Humble library: reusing cached filterUserLibrary action id");
            entry
        }
        None => {
            let found =
                discover_action_id(ctx, cookie, LIBRARY_PATH, ServerAction::Library, None).await?;
            match found {
                Discovery::Found(entry) => {
                    cache.set(ServerAction::Library, Some(entry.clone()));
                    entry
                }
                other => return Ok(not_found(other).unwrap_or(Fetched::SessionExpired)),
            }
        }
    };

    // The one session of the run: after any discovery, before the first post.
    let session = match open_session(ctx, LIBRARY_PATH).await {
        Ok(session) => session,
        Err(e) if is_signed_out(&e) => return Ok(Fetched::SessionExpired),
        Err(e) => return Err(action_error(&e)),
    };

    let token = ctx.shutdown.token();
    let mut orders: Vec<JsValue> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut total_pages = 1.0_f64;
    let mut total_docs: Option<f64> = None;
    let mut rediscovered = !reused_cached;
    let mut pages_fetched = 0u32;
    let mut prev_state = initial_library_state();

    let mut page: u32 = 1;
    while f64::from(page) <= total_pages {
        if page > HUMBLE_LIBRARY_MAX_PAGES {
            ctx.warn(&format!(
                "Humble library: page cap {HUMBLE_LIBRARY_MAX_PAGES} exceeded"
            ));
            return Ok(Fetched::SchemaError(Some("page cap exceeded".to_string())));
        }
        if token.is_cancelled() {
            return Err(AdapterError::Shutdown);
        }
        if page > 1 {
            gap(ctx, LIBRARY_PAGE_GAP_MS).await?;
        }

        let mut outcome = library_page_logged(ctx, &session, &action.id, page, &prev_state).await?;
        if matches!(outcome, PageOutcome::Stale) && !rediscovered {
            // The id changed (a deploy) or the cache was wrong: re-scrape once, in the same session.
            rediscovered = true;
            ctx.info("Humble library: action id stale, re-discovering");
            let found = discover_action_id(
                ctx,
                cookie,
                LIBRARY_PATH,
                ServerAction::Library,
                Some(&action),
            )
            .await?;
            match found {
                Discovery::Found(entry) => {
                    cache.set(ServerAction::Library, Some(entry.clone()));
                    action = entry;
                }
                other => {
                    cache.set(ServerAction::Library, None);
                    return Ok(not_found(other).unwrap_or(Fetched::SessionExpired));
                }
            }
            outcome = library_page_logged(ctx, &session, &action.id, page, &prev_state).await?;
        }
        let parsed = match outcome {
            PageOutcome::Ok(parsed) => parsed,
            PageOutcome::Stale => {
                cache.set(ServerAction::Library, None);
                return Ok(Fetched::SchemaError(Some("action rejected".to_string())));
            }
            PageOutcome::SchemaError(raw) => return Ok(Fetched::SchemaError(Some(raw))),
            PageOutcome::SessionExpired => return Ok(Fetched::SessionExpired),
            PageOutcome::AccessDenied => return Ok(Fetched::AccessDenied),
        };

        pages_fetched += 1;
        if page == 1 {
            total_pages = parsed.total_pages;
            total_docs = parsed.total_docs;
        }
        // Paging self-check: a server that ignores the paging fields silently re-serves page 1. A
        // partial library must never be returned as complete (the caller prunes the cache against it).
        let reported_page = parsed.page;
        let mut fresh = 0usize;
        for item in &parsed.results {
            if let Some(JsValue::String(id)) = item.get("id") {
                if seen_ids.insert(id.clone()) {
                    fresh += 1;
                }
            }
            if let Some(order) = item_to_order_detail(ctx, item) {
                if let Some(JsValue::String(gamekey)) = order.get("gamekey") {
                    if !gamekey.is_empty() && seen.insert(gamekey.clone()) {
                        orders.push(order);
                    }
                }
            }
        }
        let page_differs = reported_page.is_some_and(|reported| reported != f64::from(page));
        if page_differs || (!parsed.results.is_empty() && fresh == 0) {
            ctx.warn(&format!(
                "Humble library: paging not honored (requested page {page}, server reported {}, {fresh} new items) - refusing a partial library",
                reported_page.map_or_else(|| "none".to_string(), js_number_to_string)
            ));
            return Ok(Fetched::SchemaError(Some("paging not honored".to_string())));
        }
        let empty = parsed.results.is_empty();
        prev_state = parsed.raw_row;
        if empty {
            break;
        }
        page += 1;
    }

    if let Some(docs) = total_docs {
        if (seen_ids.len() as f64) < docs {
            ctx.warn(&format!(
                "Humble library: incomplete ({} of totalDocs={}) - refusing a partial library",
                seen_ids.len(),
                js_number_to_string(docs)
            ));
            return Ok(Fetched::SchemaError(Some("incomplete library".to_string())));
        }
    }

    ctx.info(&format!(
        "Humble library: fetched totalDocs={} totalPages={} pagesFetched={pages_fetched} items={}",
        total_docs.map_or_else(|| "unknown".to_string(), js_number_to_string),
        js_number_to_string(total_pages),
        orders.len()
    ));
    Ok(Fetched::Ok(orders))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> JsValue {
        serde_json::from_str(text).expect("valid JSON")
    }

    #[test]
    fn the_parts_are_the_underscore_one_fields_then_the_root_part_last() {
        let parts = library_parts(2, &parse(r#"{"results":[],"requestId":"1"}"#));
        let names: Vec<&str> = parts.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "_1_requestId",
                "_1_query",
                "_1_sort",
                "_1_cursor",
                "_1_page",
                "_1_limit",
                "_1_hideRevealed",
                "_1_hideExpired",
                "_1_dateExpires",
                "0"
            ]
        );
        let value = |n: &str| parts.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
        assert_eq!(value("_1_requestId"), Some("2"));
        assert_eq!(value("_1_cursor"), Some("10"));
        assert_eq!(value("_1_page"), Some("2"));
        assert_eq!(value("_1_limit"), Some("5"));
        assert_eq!(
            value("0"),
            Some(r#"[{"results":[],"requestId":"1"},"$K1"]"#)
        );
    }

    #[test]
    fn page_one_posts_the_initial_state_and_counts_the_request_id_from_zero() {
        let parts = library_parts(1, &initial_library_state());
        let value = |n: &str| parts.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
        assert_eq!(value("_1_requestId"), Some("1"));
        assert_eq!(
            value("0"),
            Some(
                r#"[{"results":[],"pagination":{"page":1,"totalPages":1,"totalDocs":0},"success":true},"$K1"]"#
            )
        );
    }

    #[test]
    fn a_page_is_posted_from_its_own_address_with_only_the_allowlisted_headers() {
        let post = library_post("s", "abc", 3, &initial_library_state());
        assert_eq!(post.path, "/home/library?page=3");
        assert_eq!(post.referrer.as_deref(), Some("/home/library?page=3"));
        assert!(post.redirect == ActionRedirect::Manual);
        let names: Vec<&str> = post.headers.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["accept", "next-action", "next-router-state-tree"]);
        assert_eq!(page_path(1), "/home/library");
    }
}
