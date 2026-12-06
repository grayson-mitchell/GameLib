//! The Humble server-action id owner and discovery (`actionIdCache.ts` and `discoverActionId` in
//! `adapter.ts`).
//!
//! The ids are Next.js build artifacts. The adapter scrapes them at runtime from the public JS chunks
//! Humble serves, caches them per boot in [`HumbleActionIdCache`] (one per `HumbleCtx`), and
//! re-discovers one only when a post proves it stale. A new boot starts empty. The cache holds
//! `{id, chunk}` and nothing else: never a cookie, a gamekey or a response body.

use std::sync::{Mutex, MutexGuard};

use regex::Regex;

use super::session::{
    cookie_header, ACCEPT_ENCODING, BROWSER_UA, HUMBLE_BASE_URL, REQUEST_TIMEOUT,
};
use super::{gap, send, AdapterError, ServerCall};
use crate::ctx::HumbleCtx;
use crate::http::Request;

/// The gap between two chunk fetches (`CHUNK_FETCH_GAP_MS`).
pub const CHUNK_FETCH_GAP_MS: u64 = 150;

/// A discovered server-action id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionIdEntry {
    /// The server-action id (a 40-44 character hex string).
    pub id: String,
    /// The chunk path the id was found in (the search-first hint).
    pub chunk: String,
}

/// The two server actions the adapter calls. Each has its own slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerAction {
    Library,
    Redeem,
}

impl ServerAction {
    /// The action's name in Humble's chunk text.
    pub fn name(self) -> &'static str {
        match self {
            ServerAction::Library => "filterUserLibrary",
            ServerAction::Redeem => "redeemEntitlementAction",
        }
    }
}

/// The boot's action-id owner.
#[derive(Default)]
pub struct HumbleActionIdCache {
    library: Mutex<Option<ActionIdEntry>>,
    redeem: Mutex<Option<ActionIdEntry>>,
}

impl HumbleActionIdCache {
    pub fn new() -> HumbleActionIdCache {
        HumbleActionIdCache::default()
    }

    fn slot(&self, action: ServerAction) -> MutexGuard<'_, Option<ActionIdEntry>> {
        let slot = match action {
            ServerAction::Library => &self.library,
            ServerAction::Redeem => &self.redeem,
        };
        slot.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, action: ServerAction) -> Option<ActionIdEntry> {
        self.slot(action).clone()
    }

    pub fn set(&self, action: ServerAction, entry: Option<ActionIdEntry>) {
        *self.slot(action) = entry;
    }
}

/// What a discovery answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Discovery {
    Found(ActionIdEntry),
    SessionExpired,
    AccessDenied,
    /// The page was not a page, or no chunk names the action.
    NotFound,
}

/// The chunk paths a page lists, in first-seen order and without repeats (`/_next/static/...js`).
pub fn script_paths(page: &str) -> Vec<String> {
    // The class is spelled out (no `\w`): `[A-Za-z0-9_\-/()[\].%~]` as the TypeScript has it.
    let pattern = Regex::new(r"/_next/static/[A-Za-z0-9_\-/()\[\].%~]+\.js");
    let Ok(pattern) = pattern else {
        return Vec::new();
    };
    let mut seen: Vec<String> = Vec::new();
    for found in pattern.find_iter(page) {
        let path = found.as_str();
        if !seen.iter().any(|s| s == path) {
            seen.push(path.to_string());
        }
    }
    seen
}

/// The id a chunk's text binds to `action_name`: `"<40-44 hex>",<up to 60 non-quote chars>"<name>"`.
pub fn find_action_id(chunk_text: &str, action_name: &str) -> Option<String> {
    let pattern = Regex::new(&format!(
        r#""([0-9a-f]{{40,44}})",[^"]{{0,60}}"{action_name}""#
    ))
    .ok()?;
    pattern
        .captures(chunk_text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

/// Scrapes the id of `action` from the chunks the authenticated page `page_path` lists. The
/// previously known chunk is tried first (it is unchanged across a non-deploy; a fresh deploy renames
/// it and falls through to the full scan). Chunks are fetched 150 ms apart.
///
/// Status mapping as the TypeScript: 401 is session expired; 403 and 429 are access denied; a 5xx
/// throws `library page <status>`; any other non-200 is a redirect to the auth host (session expired)
/// or not found.
pub async fn discover_action_id(
    ctx: &HumbleCtx,
    cookie: &str,
    page_path: &str,
    action: ServerAction,
    known: Option<&ActionIdEntry>,
) -> Result<Discovery, AdapterError> {
    let page = send(
        ctx,
        Request::get(format!("{HUMBLE_BASE_URL}{page_path}"), REQUEST_TIMEOUT)
            .header("Accept", "text/html")
            .header("Cookie", &cookie_header(cookie))
            .header("User-Agent", BROWSER_UA)
            .header("Accept-Encoding", ACCEPT_ENCODING),
    )
    .await?;
    match page.status {
        401 => return Ok(Discovery::SessionExpired),
        403 | 429 => return Ok(Discovery::AccessDenied),
        status if status >= 500 => {
            return Err(AdapterError::Server {
                call: ServerCall::LibraryPage,
                status,
            })
        }
        200 => {}
        _ => {
            let to_auth = page
                .header("location")
                .is_some_and(|location| location.contains("auth.humblebundle.com"));
            return Ok(if to_auth {
                Discovery::SessionExpired
            } else {
                Discovery::NotFound
            });
        }
    }
    let body = String::from_utf8_lossy(&page.body).into_owned();
    let scripts = script_paths(&body);
    let ordered: Vec<String> = match known {
        Some(known) => std::iter::once(known.chunk.clone())
            .chain(scripts.iter().filter(|s| **s != known.chunk).cloned())
            .filter(|s| scripts.contains(s))
            .collect(),
        None => scripts.clone(),
    };
    let mut fetched = 0usize;
    for chunk in &ordered {
        if fetched > 0 {
            gap(ctx, CHUNK_FETCH_GAP_MS).await?;
        }
        fetched += 1;
        let response = send(
            ctx,
            Request::get(format!("{HUMBLE_BASE_URL}{chunk}"), REQUEST_TIMEOUT)
                .header("Accept", "application/json, text/plain, */*")
                .header("User-Agent", BROWSER_UA)
                .header("Accept-Encoding", ACCEPT_ENCODING),
        )
        .await?;
        let text = String::from_utf8_lossy(&response.body);
        if let Some(id) = find_action_id(&text, action.name()) {
            ctx.info(&format!(
                "Humble library: discovered {} action after {fetched} chunk fetches (of {})",
                action.name(),
                scripts.len()
            ));
            return Ok(Discovery::Found(ActionIdEntry {
                id,
                chunk: chunk.clone(),
            }));
        }
    }
    ctx.warn(&format!(
        "Humble library: {} action id not found in {fetched} chunks",
        action.name()
    ));
    Ok(Discovery::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_has_one_slot_per_action_and_clears() {
        let cache = HumbleActionIdCache::new();
        assert_eq!(cache.get(ServerAction::Library), None);
        let entry = ActionIdEntry {
            id: "a".repeat(42),
            chunk: "/_next/static/chunks/x.js".to_string(),
        };
        cache.set(ServerAction::Library, Some(entry.clone()));
        assert_eq!(cache.get(ServerAction::Library), Some(entry));
        assert_eq!(cache.get(ServerAction::Redeem), None);
        cache.set(ServerAction::Library, None);
        assert_eq!(cache.get(ServerAction::Library), None);
    }

    #[test]
    fn script_paths_are_deduplicated_in_first_seen_order() {
        let page = r#"<script src="/_next/static/chunks/a.js"></script>
            <script src="/_next/static/chunks/(grp)/b-1.js"></script>
            <script src="/_next/static/chunks/a.js"></script>
            /_next/static/css/not-js.css"#;
        assert_eq!(
            script_paths(page),
            [
                "/_next/static/chunks/a.js",
                "/_next/static/chunks/(grp)/b-1.js"
            ]
        );
    }

    #[test]
    fn the_id_is_the_hex_string_that_precedes_the_action_name() {
        let id = "ab".repeat(21);
        let chunk =
            format!("x(\"{id}\",a0.callServer,void 0,a0.findSourceMapURL,\"filterUserLibrary\")");
        assert_eq!(
            find_action_id(&chunk, "filterUserLibrary"),
            Some(id.clone())
        );
        assert_eq!(find_action_id(&chunk, "redeemEntitlementAction"), None);
        // 39 and 45 hex characters are not ids; neither is an id with a quote between it and the name.
        let short = format!("\"{}\",\"filterUserLibrary\"", "a".repeat(39));
        assert_eq!(find_action_id(&short, "filterUserLibrary"), None);
        let far = format!("\"{id}\",\"x\",\"filterUserLibrary\"");
        assert_eq!(find_action_id(&far, "filterUserLibrary"), None);
    }
}
