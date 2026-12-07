//! Disconnect (D-18, D-26): the account, its secrets and its web session, wiped, and never a failure to
//! the caller.
//!
//! In order: the sync fence is invalidated (an in-flight sync must not repopulate what is cleared next);
//! the config, library and sync state are cleared (the credential boundary first); the sign-out epoch is
//! bumped and the sidecar told; the keyring secrets are deleted, each slot's cache invalidated before its
//! delete; then the web session is wiped from the shared WebView jar. A step that fails is one warning and
//! the rest still run: the stored credential is gone before any window is opened, so a failed wipe can
//! never leave it on disk.
//!
//! The seven user-state files (revealed keys, overrides, gift stamps, the audit trail, locally redeemed
//! keys, notified expirations, settle declines) and the Steam app-id cache are deliberately NOT touched:
//! clearing them would regress a revealed key to unrevealed, forfeit a gift-link opportunity or drop a
//! user's "not the same game" correction (D-04, D-30, D-42, D-43, D-59). [`clear_on_disconnect`] is the
//! one list of what is cleared.
//!
//! The web-session wipe is the login window's jar and origin storage, which is also what the action
//! transport's hidden window sends with every server-action post: signing the jar out signs the
//! transport out too, until the next sign-in fills it again (debug `humble-library-cloudflare-403`).
//!
//! `clearHumbleStorage` runs FIRST and `clearHumbleCookies` LAST, on purpose. Web storage is origin
//! scoped, so clearing it must load a real Humble page, and Humble's page answers that load by setting
//! cookies; whichever step runs last decides what the jar holds when disconnect finishes. The cookie
//! step's own closing census can only certify a clean jar if nothing follows it. Measured live on Windows
//! 11, 2026-11-11: a storage window re-seeded two Humble cookies behind a census that had already
//! certified the jar clean.
//!
//! The cookie window exists only to hang the app-wide jar off. Off macOS it opens a handle origin that
//! never resolves, because a window built on a Humble page keeps rewriting Humble cookies into the jar
//! while the delete runs (measured live on Windows: 23 of 31 survived the first pass); macOS keeps the
//! live origin, whose eviction path was live-gated against that window.

use std::sync::Arc;

use super::{
    classify_cookie_read, CookieReadVerdict, HUMBLE_COOKIE_CLEAR_HANDLE_ORIGIN,
    HUMBLE_COOKIE_DOMAIN,
};
use crate::adapter::session::HUMBLE_BASE_URL;
use crate::ctx::{CookieRead, HumbleCtx, LoginWindow, Platform};
use crate::stores::clear_on_disconnect;
use crate::user::sign_in::note_signed_out;

/// `HumbleUser.disconnect()`. Never fails.
pub async fn disconnect(ctx: &HumbleCtx) {
    // Fence off any IN-FLIGHT sync before the wipes: it captured the cookie at its start and would
    // otherwise keep making authenticated requests and push the pre-disconnect inventory back over the
    // cleared state.
    ctx.sync_fence.invalidate();

    // The credential boundary first: the config (which holds the signed-in flag), then the library cache
    // and the sync state, which a re-sync rebuilds.
    let report = clear_on_disconnect(ctx);
    if !report.is_complete() {
        ctx.warn("Humble disconnect: a state file could not be cleared");
    }
    // A probe that began before this disconnect must not write a verdict over the cleared account.
    note_signed_out(ctx);

    // The keyring secrets: each slot's cache is invalidated before its delete, so a failed delete is
    // never answered from a stale cache. Total: a failure is one warning from the owner.
    ctx.secrets.clear(ctx).await;

    let Some(window) = ctx.login.clone() else {
        ctx.warn("Humble disconnect: no login window is wired, the web session was not wiped");
        return;
    };
    if wipe_storage(ctx, &window).await.is_err() {
        ctx.warn("Humble partition wipe step clearHumbleStorage failed (continuing)");
    }
    if wipe_cookies(ctx, &window).await.is_err() {
        ctx.warn("Humble partition wipe step clearHumbleCookies failed (continuing)");
    }
}

/// The step failed: the caller logs one warning for it.
struct StepFailed;

/// `clearHumbleStorage`: localStorage, sessionStorage, IndexedDB, Cache Storage and service-worker
/// registrations of Humble's own origin only (same-origin policy scopes it by construction). The window
/// is opened and closed by the shell inside the call. Only COUNTS are logged.
async fn wipe_storage(ctx: &HumbleCtx, window: &Arc<dyn LoginWindow>) -> Result<(), StepFailed> {
    let report = window
        .clear_storage(HUMBLE_BASE_URL.to_string(), ctx.login_user_agent())
        .await
        .map_err(|_| StepFailed)?;
    ctx.info(&format!(
        "Humble disconnect: cleared storage - localStorage={}, sessionStorage={}, indexedDB={}, caches={}, serviceWorkers={}",
        report.local_storage.text(),
        report.session_storage.text(),
        report.indexed_db.text(),
        report.caches.text(),
        report.service_workers.text(),
    ));
    Ok(())
}

/// One side of the paired jar census.
struct Census {
    /// `None` when the read failed.
    total: Option<u64>,
    matched: u64,
    verdict: CookieReadVerdict,
}

impl Census {
    fn side(&self) -> String {
        match self.total {
            None => format!(
                "total=unavailable, matched=unavailable, verdict={}",
                self.verdict.word()
            ),
            Some(total) => format!(
                "total={total}, matched={}, verdict={}",
                self.matched,
                self.verdict.word()
            ),
        }
    }
}

/// Reads the jar through the cookie-domain direction (the cookie's own domain first, the fixed target
/// second), which counts the leading-dot and subdomain-scoped cookies the page-host direction silently
/// excludes. A rejecting read never blocks the clear: the census is evidence about it, not part of it.
async fn read_census(
    ctx: &HumbleCtx,
    window: &Arc<dyn LoginWindow>,
    label: &str,
    ever_proved_live: &mut bool,
) -> Census {
    let read: Result<CookieRead, _> = window
        .cookies_for_domain(
            label.to_string(),
            HUMBLE_COOKIE_DOMAIN.to_string(),
            Vec::new(),
        )
        .await;
    match read {
        Ok(read) => {
            if read.total > 0 {
                *ever_proved_live = true;
            }
            Census {
                total: Some(read.total),
                matched: read.matched.len() as u64,
                verdict: classify_cookie_read(Some(read.total), *ever_proved_live),
            }
        }
        Err(_) => {
            ctx.warn(
                "Humble disconnect: cookie census read failed (non-fatal, evidence unavailable for this side)",
            );
            Census {
                total: None,
                matched: 0,
                verdict: classify_cookie_read(None, *ever_proved_live),
            }
        }
    }
}

/// `clearHumbleCookies`: a hidden window, a before census, the domain-scoped clear, an after census, and
/// the window closed on every path. Only integers and fixed words are logged, never a cookie name,
/// domain or value.
async fn wipe_cookies(ctx: &HumbleCtx, window: &Arc<dyn LoginWindow>) -> Result<(), StepFailed> {
    let origin = if ctx.platform == Platform::Mac {
        HUMBLE_BASE_URL
    } else {
        HUMBLE_COOKIE_CLEAR_HANDLE_ORIGIN
    };
    let label = window
        .open(origin.to_string(), false, ctx.login_user_agent())
        .await
        .map_err(|_| StepFailed)?;

    let done = clear_and_census(ctx, window, &label).await;

    // Closed unconditionally, even when the clear failed, so a failed clear never leaks the window.
    if window.close(label).await.is_err() {
        ctx.warn("Humble disconnect: cookie-clear window close failed (non-fatal)");
    }
    done
}

async fn clear_and_census(
    ctx: &HumbleCtx,
    window: &Arc<dyn LoginWindow>,
    label: &str,
) -> Result<(), StepFailed> {
    let mut ever_proved_live = false;
    let before = read_census(ctx, window, label, &mut ever_proved_live).await;
    let deleted = window
        .clear_cookies(label.to_string(), HUMBLE_COOKIE_DOMAIN.to_string())
        .await
        .map_err(|_| StepFailed)?;
    // This step runs LAST, so `after` is the final word on the jar.
    let after = read_census(ctx, window, label, &mut ever_proved_live).await;

    let surviving_non_humble = match after.total {
        None => "unavailable".to_string(),
        Some(total) => total.saturating_sub(after.matched).to_string(),
    };
    ctx.info(&format!(
        "Humble disconnect: cookie census before({}) after({}) deleted={deleted} survivingNonHumble={surviving_non_humble}",
        before.side(),
        after.side(),
    ));

    // Domain-scoped <=> M1 == 0 AND (T0 - T1) == M0 AND D == M0. A side that is unavailable (a failed
    // read, or a jar never proven live) can never PASS: it is reported as incomplete, never as clean.
    match (before.total, after.total) {
        (Some(before_total), Some(after_total)) => {
            let mut failures = Vec::new();
            if after.matched != 0 {
                failures.push(format!("matched-after={} (expected 0)", after.matched));
            }
            let shrank = before_total as i64 - after_total as i64;
            if shrank != before.matched as i64 {
                failures.push(format!(
                    "jar shrank by {shrank}, expected exactly matched-before={}",
                    before.matched
                ));
            }
            if deleted != before.matched {
                failures.push(format!(
                    "deleted={deleted}, expected matched-before={}",
                    before.matched
                ));
            }
            if !failures.is_empty() {
                // A blanket wipe (or any other clear that was not domain-scoped) must be LOUD.
                ctx.warn(&format!(
                    "Humble disconnect: cookie census discrepancy - clear may not have been domain-scoped: {}",
                    failures.join("; ")
                ));
            }
        }
        _ => ctx.warn(
            "Humble disconnect: cookie census incomplete - domain-scope arithmetic cannot be verified (a census read was unavailable)",
        ),
    }
    ctx.info(&format!(
        "Humble disconnect: cleared {deleted} humblebundle.com cookie(s)"
    ));
    Ok(())
}
