//! The redeem action (`redeemEntitlementAction`, `postRedeemAction` and `revealKey` in `adapter.ts`),
//! posted through the action transport.
//!
//! The action id is scraped from the chunks of the key's own order page `/home/library/content/<id>`
//! (the library scan does not find it: `recorded/real/NOTES.md` item 19), cached per boot, and
//! re-discovered once if a post proves it stale. One action session is opened on that same page after
//! the discovery and closed on every path; the single post is a text body, `JSON.stringify` of
//! `[keyId, keyIntegrationId, "$undefined"]` (the omitted third argument, the provider sign-in result,
//! is the `"$undefined"` marker), with the caller headers `accept`, `content-type`
//! (`text/plain;charset=UTF-8`) and `next-action`, the page path as the referrer and redirect manual.
//!
//! Cloudflare's block page (an HTML 403) is access denied here exactly as in the TypeScript; the
//! adapter's log line classifies it as an edge block by the page's own markers, with the status and the
//! byte count only. There is no fallback route: a blocked reveal is reported, not retried elsewhere
//! (D-26 re-decided in 94-26).
//!
//! The result and every log line hold no key, cookie or gamekey.

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};

use super::action_ids::{discover_action_id, ActionIdEntry, Discovery, ServerAction};
use super::flight::{parse_redeem_flight, to_json_strings};
use super::library_action::{gate, is_signed_out, open_session, post_in, Gate, LIBRARY_PATH};
use super::{action_error, js_length, AdapterError, ServerCall};
use crate::action::{ActionBody, ActionPost, ActionRedirect, ActionSessionGuard};
use crate::ctx::HumbleCtx;

/// What `encodeURIComponent` leaves alone besides ASCII letters and digits: `- _ . ! ~ * ' ( )`.
const URI_COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// `encodeURIComponent`.
pub fn encode_uri_component(text: &str) -> String {
    utf8_percent_encode(text, URI_COMPONENT).to_string()
}

/// The key's own order page path: `/home/library/content/<encodeURIComponent(id)>`, where `id` is the
/// library row's `id` (the one this app calls the gamekey).
///
/// The segment is the address the operator's browser really used (the 94-10 HAR: one page GET and the
/// server-action POSTs to it), not the `/home/library/<gamekey>` the TypeScript built. The capture stores
/// the whole tail as `REDACTED`, so it cannot say that `<id>` is the row's `id`; 94-32 item 2 proves it live.
/// A wrong id fails safe: the page carries no redeem action, so discovery answers a schema error and no
/// post is sent, and no key is consumed. This is the single place the address is built.
pub fn key_page_path(gamekey: &str) -> String {
    format!("{LIBRARY_PATH}/content/{}", encode_uri_component(gamekey))
}

/// What a reveal answered. Holds a key value: nothing here derives `Debug`.
pub enum RedeemResult {
    /// The revealed key.
    Ok {
        key: String,
    },
    /// The server ran the action and refused (`success: false`): already redeemed, order unavailable,
    /// rate limited, ...
    RejectedByServer,
    SessionExpired,
    AccessDenied,
    /// An unrecognised shape, a missing key, an undiscoverable or stale action id. The text is a fixed
    /// category or a shape, never a body.
    SchemaError(Option<String>),
}

impl std::fmt::Debug for RedeemResult {
    /// The variant only: `Ok` would otherwise print the key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            RedeemResult::Ok { .. } => "Ok(..)",
            RedeemResult::RejectedByServer => "RejectedByServer",
            RedeemResult::SessionExpired => "SessionExpired",
            RedeemResult::AccessDenied => "AccessDenied",
            RedeemResult::SchemaError(_) => "SchemaError(..)",
        })
    }
}

/// The post for one redeem.
pub fn redeem_post(
    session_id: &str,
    action_id: &str,
    page_path: &str,
    key_id: &str,
    key_integration_id: &str,
) -> ActionPost {
    ActionPost {
        session_id: session_id.to_string(),
        path: page_path.to_string(),
        headers: vec![
            ("accept".to_string(), "text/x-component".to_string()),
            (
                "content-type".to_string(),
                "text/plain;charset=UTF-8".to_string(),
            ),
            ("next-action".to_string(), action_id.to_string()),
        ],
        body: ActionBody::Text(to_json_strings(&[key_id, key_integration_id, "$undefined"])),
        referrer: Some(page_path.to_string()),
        redirect: ActionRedirect::Manual,
    }
}

/// One post's outcome (`RedeemPost`).
enum Posted {
    Ok(super::flight::RedeemRow),
    Stale,
    SessionExpired,
    AccessDenied,
    SchemaError(String),
}

async fn post_redeem(
    ctx: &HumbleCtx,
    session: &ActionSessionGuard,
    action_id: &str,
    page_path: &str,
    key_id: &str,
    key_integration_id: &str,
) -> Result<Posted, AdapterError> {
    let post = redeem_post(
        session.session_id(),
        action_id,
        page_path,
        key_id,
        key_integration_id,
    );
    let reply = match post_in(ctx, session, post).await {
        Ok(reply) => reply,
        Err(e) if is_signed_out(&e) => return Ok(Posted::SessionExpired),
        Err(e) => return Err(action_error(&e)),
    };
    match gate(ctx, "reveal", ServerCall::RedeemAction, &reply)? {
        Some(Gate::SessionExpired) => return Ok(Posted::SessionExpired),
        Some(Gate::AccessDenied) => return Ok(Posted::AccessDenied),
        Some(Gate::Stale) => return Ok(Posted::Stale),
        None => {}
    }
    match parse_redeem_flight(&reply.body) {
        Some(row) => Ok(Posted::Ok(row)),
        None => {
            // Shape only: status, content type, flight row count. Never the body.
            Ok(Posted::SchemaError(format!(
                "status={} contentType={} rows={} bytes={}",
                reply.status,
                reply.content_type.as_deref().unwrap_or(""),
                reply.body.split('\n').count(),
                js_length(&reply.body)
            )))
        }
    }
}

/// A server word safe for a log line: a short lowercase token, else `other`.
fn log_token(text: Option<&str>) -> &str {
    match text {
        Some(t)
            if !t.is_empty()
                && t.len() <= 40
                && t.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'
                }) =>
        {
            t
        }
        Some(_) => "other",
        None => "none",
    }
}

/// Reveals a key through `redeemEntitlementAction(keyId, keyIntegrationId, signInResult?)`.
/// `key_integration_id` is the key's `keyindex` (its integration id) and `key_id` its machine name.
pub async fn redeem_entitlement(
    ctx: &HumbleCtx,
    cookie: &str,
    gamekey: &str,
    key_id: &str,
    key_integration_id: &str,
) -> Result<RedeemResult, AdapterError> {
    let _registrant = ctx.shutdown.register("humble-adapter");
    let started_at = ctx.clock.now_ms();
    let page_path = key_page_path(gamekey);
    let cache = &ctx.action_ids;
    let mut rediscovered = false;
    let mut session: Option<ActionSessionGuard> = None;
    loop {
        let action: ActionIdEntry = match cache.get(ServerAction::Redeem) {
            Some(entry) => entry,
            None => {
                let found =
                    discover_action_id(ctx, cookie, &page_path, ServerAction::Redeem, None).await?;
                match found {
                    Discovery::Found(entry) => {
                        cache.set(ServerAction::Redeem, Some(entry.clone()));
                        rediscovered = true;
                        entry
                    }
                    Discovery::NotFound => {
                        return Ok(RedeemResult::SchemaError(Some(
                            "redeem action id not found".to_string(),
                        )))
                    }
                    Discovery::SessionExpired => return Ok(RedeemResult::SessionExpired),
                    Discovery::AccessDenied => return Ok(RedeemResult::AccessDenied),
                }
            }
        };
        // One session on the key's page, opened after any discovery and kept for a re-discovery.
        if session.is_none() {
            session = Some(match open_session(ctx, &page_path).await {
                Ok(opened) => opened,
                Err(e) if is_signed_out(&e) => return Ok(RedeemResult::SessionExpired),
                Err(e) => return Err(action_error(&e)),
            });
        }
        let Some(open) = session.as_ref() else {
            return Err(AdapterError::Action("no-session"));
        };
        let posted = post_redeem(
            ctx,
            open,
            &action.id,
            &page_path,
            key_id,
            key_integration_id,
        )
        .await?;
        let row = match posted {
            Posted::Stale => {
                cache.set(ServerAction::Redeem, None);
                if rediscovered {
                    return Ok(RedeemResult::SchemaError(Some("stale".to_string())));
                }
                continue;
            }
            Posted::SchemaError(detail) => {
                ctx.warn(&format!(
                    "Humble adapter: reveal response unrecognised ({} bytes of detail)",
                    detail.len()
                ));
                return Ok(RedeemResult::SchemaError(Some(detail)));
            }
            Posted::SessionExpired => return Ok(RedeemResult::SessionExpired),
            Posted::AccessDenied => return Ok(RedeemResult::AccessDenied),
            Posted::Ok(row) => row,
        };
        if !row.success {
            ctx.warn(&format!(
                "Humble adapter: reveal rejected by server errorKind={} orderStatus={}",
                log_token(row.error_kind.as_deref()),
                log_token(row.order_status.as_deref())
            ));
            return Ok(RedeemResult::RejectedByServer);
        }
        let Some(key) = row.key.filter(|k| !k.is_empty()) else {
            ctx.warn(&format!(
                "Humble adapter: reveal succeeded without a key orderStatus={}",
                log_token(row.order_status.as_deref())
            ));
            return Ok(RedeemResult::SchemaError(None));
        };
        ctx.info(&format!(
            "Humble adapter: redeemEntitlementAction reveal succeeded keyPresent=true durationMs={}",
            ctx.clock.now_ms().saturating_sub(started_at)
        ));
        return Ok(RedeemResult::Ok { key });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_uri_component_keeps_what_javascript_keeps_and_escapes_the_rest() {
        assert_eq!(
            encode_uri_component("fake-gamekey_0001.~!*'()"),
            "fake-gamekey_0001.~!*'()"
        );
        assert_eq!(encode_uri_component("a b/c?d=é"), "a%20b%2Fc%3Fd%3D%C3%A9");
        assert_eq!(key_page_path("a/b"), "/home/library/content/a%2Fb");
    }

    #[test]
    fn the_body_is_json_stringify_of_the_three_arguments() {
        let post = redeem_post("s", "id", "/home/library/g", "k\"1", "steam");
        match post.body {
            ActionBody::Text(text) => assert_eq!(text, r#"["k\"1","steam","$undefined"]"#),
            ActionBody::Multipart(_) => panic!("a redeem is a text post"),
        }
        let names: Vec<&str> = post.headers.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["accept", "content-type", "next-action"]);
        assert_eq!(post.referrer.as_deref(), Some("/home/library/g"));
    }

    #[test]
    fn a_server_word_is_logged_only_when_it_is_a_short_token() {
        assert_eq!(log_token(Some("already_redeemed")), "already_redeemed");
        assert_eq!(log_token(Some("Has Spaces and a Key-1234")), "other");
        assert_eq!(log_token(Some(&"a".repeat(41))), "other");
        assert_eq!(log_token(None), "none");
    }

    #[test]
    fn a_result_prints_its_variant_and_never_the_key() {
        let shown = format!(
            "{:?}",
            RedeemResult::Ok {
                key: "SECRET-KEY".to_string()
            }
        );
        assert!(!shown.contains("SECRET"), "{shown}");
    }
}
