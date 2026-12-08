//! The two wipe steps of the sign-out (`user.ts` 263-646): the storage step and the cookie step, ported statement for
//! statement. Both drive the shell's login window through [`gamelib_core::login_window::LoginWindow`].
//!
//! ORDER IS LOAD-BEARING (`epic-cookie-clear-read-divergence`): the storage step runs first and the cookie step last. Web
//! storage is origin-scoped, so the storage step has to load a real document from Epic's own origin, and Epic answers that
//! load by setting cookies; the cookie sweep, and its closing verification, are what clean up after it.
//!
//! A cookie value is never logged or formatted: the core cookie types have no `Debug`, and the lines below carry counts,
//! verdict words and host names only (T-91.1-15).
//!
//! Where the TS logged or threw a JavaScript `Error` raised by the seam, Rust names the seam's fixed word instead
//! (`golden/logout/deltas.json`, `legendary-window-error-fixed-word`).

use std::time::Duration;

use gamelib_core::login_window::LoginWindowError;
use gamelib_log::Level;
use tokio_util::sync::CancellationToken;

use super::{
    standard_browser_user_agent, COOKIE_HANDLE_ORIGIN, EPIC_COOKIE_CLEAR_NO_WINDOW_LABEL,
    EPIC_COOKIE_HOSTS, EPIC_LOGIN_ORIGIN,
};
use crate::ctx::{LegendaryCtx, Platform};

/// How long a close may take once the app is shutting down: inside the exit budget's drain share.
const CLOSE_BOUND: Duration = Duration::from_millis(2_000);

/// Why a wipe step did not complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepError {
    /// The login window failed; the text is the seam's fixed word.
    Window(&'static str),
    /// The step's own verdict (a clear that removed nothing, a residual cookie): the TS message.
    Failed(String),
    /// The app began shutting down.
    Cancelled,
}

impl StepError {
    /// The text a log line or the op's answer carries.
    pub fn text(&self) -> String {
        match self {
            StepError::Window(word) => (*word).to_string(),
            StepError::Failed(text) => text.clone(),
            StepError::Cancelled => "cancelled".to_string(),
        }
    }
}

impl From<LoginWindowError> for StepError {
    fn from(error: LoginWindowError) -> StepError {
        StepError::Window(error.0)
    }
}

/// Races one window call against the shutdown token. The call was made when its future was created; a cancelled token
/// drops the pending future.
async fn race<T>(
    token: &CancellationToken,
    call: gamelib_core::login_window::LoginFuture<T>,
) -> Result<T, StepError> {
    tokio::select! {
        biased;
        _ = token.cancelled() => Err(StepError::Cancelled),
        done = call => done.map_err(StepError::from),
    }
}

/// `CookieReadVerdict`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    SupportedNonEmpty,
    SupportedButEmpty,
    UnsupportedOrError,
    Undecidable,
}

impl Verdict {
    pub fn text(self) -> &'static str {
        match self {
            Verdict::SupportedNonEmpty => "SUPPORTED_NONEMPTY",
            Verdict::SupportedButEmpty => "SUPPORTED_BUT_EMPTY",
            Verdict::UnsupportedOrError => "UNSUPPORTED_OR_ERROR",
            Verdict::Undecidable => "UNDECIDABLE",
        }
    }
}

/// `classifyCookieRead`: a read that threw is unsupported; a non-empty jar proves the channel; an empty one is only a real
/// "empty" when the channel proved itself earlier.
pub fn classify_cookie_read(total: Option<u64>, ever_proved_live: bool) -> Verdict {
    match total {
        None => Verdict::UnsupportedOrError,
        Some(total) if total > 0 => Verdict::SupportedNonEmpty,
        Some(_) if ever_proved_live => Verdict::SupportedButEmpty,
        Some(_) => Verdict::Undecidable,
    }
}

/// `clearEpicStorage`: the origin-scoped web-storage clear. The shell opens and closes its own hidden window for it.
/// Only counts are logged.
pub async fn clear_storage_step(
    ctx: &LegendaryCtx,
    token: &CancellationToken,
) -> Result<(), StepError> {
    if !ctx.has_login_window() {
        return Err(StepError::Window("no-window"));
    }
    let user_agent = standard_browser_user_agent(ctx.user_agent_fallback());
    let report = race(
        token,
        ctx.login_window()
            .clear_storage(EPIC_LOGIN_ORIGIN.to_string(), user_agent),
    )
    .await?;
    ctx.log(
        Level::Info,
        &format!(
            "Legendary logout: cleared storage \u{2014} localStorage={}, sessionStorage={}, indexedDB={}, caches={}, serviceWorkers={}",
            report.local_storage.text(),
            report.session_storage.text(),
            report.indexed_db.text(),
            report.caches.text(),
            report.service_workers.text()
        ),
    );
    Ok(())
}

/// `HostCookieCensus`.
struct Census {
    /// The unfiltered jar size at this read, `None` when the read itself failed.
    jar_total: Option<u64>,
    /// The cookies whose own domain is the host or a subdomain of it.
    matched: u64,
    /// `classifyCookieRead` over the jar-wide total (the log-facing verdict).
    verdict: Verdict,
}

impl Census {
    fn side(&self) -> String {
        match self.jar_total {
            None => format!(
                "total=unavailable, matched=unavailable, verdict={}",
                self.verdict.text()
            ),
            Some(total) => format!(
                "total={total}, matched={}, verdict={}",
                self.matched,
                self.verdict.text()
            ),
        }
    }
}

/// `readHostCensus`: a failing read never blocks the clear (the census is evidence about it), so it is a warning and an
/// unavailable census. A cancellation is not a failed read.
async fn read_census(
    ctx: &LegendaryCtx,
    token: &CancellationToken,
    label: &str,
    host: &str,
    ever_proved_live: &mut bool,
) -> Result<Census, StepError> {
    let call =
        ctx.login_window()
            .cookies_for_domain(label.to_string(), host.to_string(), Vec::new());
    match race(token, call).await {
        Ok(read) => {
            if read.total > 0 {
                *ever_proved_live = true;
            }
            Ok(Census {
                jar_total: Some(read.total),
                matched: read.matched.len() as u64,
                verdict: classify_cookie_read(Some(read.total), *ever_proved_live),
            })
        }
        Err(StepError::Cancelled) => Err(StepError::Cancelled),
        Err(error) => {
            ctx.log(
                Level::Warning,
                &format!(
                    "Legendary logout: {host} cookie census read failed (non-fatal, evidence unavailable for this side): {}",
                    error.text()
                ),
            );
            Ok(Census {
                jar_total: None,
                matched: 0,
                verdict: classify_cookie_read(None, *ever_proved_live),
            })
        }
    }
}

struct HostRecord {
    host: &'static str,
    before: Census,
    deleted: u64,
}

/// `clearEpicCookies`: the per-host census before, the clear, the census after, the fatality verdicts and the closing
/// verification sweep. On macOS no window is opened (the no-window label makes the shell use the default data store);
/// elsewhere one hidden window carries the cookie store and is closed whatever the sweep did.
pub async fn clear_cookies_step(
    ctx: &LegendaryCtx,
    token: &CancellationToken,
) -> Result<(), StepError> {
    // `loginWindowSeam.getOrThrow()` is the first thing the step does: with no window it fails before any window call.
    if !ctx.has_login_window() {
        return Err(StepError::Window("no-window"));
    }
    let mac = ctx.platform == Platform::Mac;
    let label = if mac {
        EPIC_COOKIE_CLEAR_NO_WINDOW_LABEL.to_string()
    } else {
        race(
            token,
            ctx.login_window().open(
                COOKIE_HANDLE_ORIGIN.to_string(),
                false,
                standard_browser_user_agent(ctx.user_agent_fallback()),
            ),
        )
        .await?
    };
    let swept = sweep(ctx, token, &label).await;
    // Closed unconditionally, even when the sweep failed or the app is shutting down, so no hidden window leaks. Not
    // raced against the token (a cancelled token would skip it), but bounded. Skipped on macOS, where none was opened.
    if !mac {
        let closed =
            tokio::time::timeout(CLOSE_BOUND, ctx.login_window().close(label.clone())).await;
        let failure = match closed {
            Ok(Ok(_)) => None,
            Ok(Err(error)) => Some(error.0),
            Err(_) => Some("timeout"),
        };
        if let Some(word) = failure {
            ctx.log(
                Level::Warning,
                &format!("Legendary logout: cookie-clear window close failed (non-fatal): {word}"),
            );
        }
    }
    swept
}

async fn sweep(
    ctx: &LegendaryCtx,
    token: &CancellationToken,
    label: &str,
) -> Result<(), StepError> {
    // Shared by the whole sweep, as one flag: it proves the read channel itself works, which is a property of the
    // channel and not of one host's content.
    let mut ever_proved_live = false;
    let host_count = EPIC_COOKIE_HOSTS.len();
    let mut total: u64 = 0;
    let mut per_domain: Vec<String> = Vec::new();
    let mut records: Vec<HostRecord> = Vec::new();

    for host in EPIC_COOKIE_HOSTS {
        let before = read_census(ctx, token, label, host, &mut ever_proved_live).await?;
        let deleted = race(
            token,
            ctx.login_window()
                .clear_cookies(label.to_string(), host.to_string()),
        )
        .await?;
        let after = read_census(ctx, token, label, host, &mut ever_proved_live).await?;
        total += deleted;
        per_domain.push(format!("{host}={deleted}"));
        ctx.log(
            Level::Info,
            &format!(
                "Legendary logout: cleared {deleted} {host} cookie(s) (measured post-removal delta) \u{2014} cookie census before({}) after({})",
                before.side(),
                after.side()
            ),
        );
        records.push(HostRecord {
            host,
            before,
            deleted,
        });
    }
    ctx.log(
        Level::Info,
        &format!(
            "Legendary logout: Epic cookie clear removed {total} cookie(s) across {host_count} Epic-owned domain(s) \u{2014} {}",
            per_domain.join(", ")
        ),
    );

    // Fatality comes from the per-host BEFORE census, not from the summed total alone: a host that provably held cookies
    // and lost none is broken even when a healthy host's removals make the sum non-zero.
    let domain_verdict = |c: &Census, live: bool| classify_cookie_read(Some(c.matched), live);
    let broken: Vec<&str> = records
        .iter()
        .filter(|r| {
            domain_verdict(&r.before, ever_proved_live) == Verdict::SupportedNonEmpty
                && r.deleted == 0
        })
        .map(|r| r.host)
        .collect();
    if !broken.is_empty() {
        return Err(StepError::Failed(format!(
            "Legendary logout: domain-scoped cookie clear removed nothing for {} despite the jar proving cookies were present beforehand ({})",
            broken.join(", "),
            per_domain.join(", ")
        )));
    } else if total == 0 {
        let all_proven_empty = records
            .iter()
            .all(|r| domain_verdict(&r.before, ever_proved_live) == Verdict::SupportedButEmpty);
        if all_proven_empty {
            ctx.log(
                Level::Info,
                &format!(
                    "Legendary logout: Epic cookie jar was already empty across all {host_count} Epic-owned domains \u{2014} nothing to clear"
                ),
            );
        } else {
            // An unreadable jar is never treated as an empty one: fail closed.
            return Err(StepError::Failed(format!(
                "Legendary logout: domain-scoped cookie clear removed nothing across all {host_count} Epic-owned domains ({})",
                per_domain.join(", ")
            )));
        }
    }

    // The closing verification sweep: the only read whose zero means "the jar is clean" rather than "the jar was clean at
    // one moment of a sequence that was still running". A zero counts only when a read happened and can be trusted.
    let mut residual_per_host: Vec<String> = Vec::new();
    let mut unconfirmed: Vec<&str> = Vec::new();
    let mut residual_total: u64 = 0;
    for host in EPIC_COOKIE_HOSTS {
        let verify = read_census(ctx, token, label, host, &mut ever_proved_live).await?;
        let trustworthy = matches!(
            verify.verdict,
            Verdict::SupportedNonEmpty | Verdict::SupportedButEmpty
        );
        if !trustworthy {
            unconfirmed.push(host);
            residual_per_host.push(format!("{host}=unconfirmed({})", verify.verdict.text()));
            continue;
        }
        residual_total += verify.matched;
        residual_per_host.push(format!("{host}={}", verify.matched));
    }
    if !unconfirmed.is_empty() {
        ctx.log(
            Level::Warning,
            &format!(
                "Legendary logout: post-clear verification COULD NOT CONFIRM the jar for {} of {host_count} domain(s) \u{2014} {}",
                unconfirmed.len(),
                residual_per_host.join(", ")
            ),
        );
        return Err(StepError::Failed(format!(
            "Legendary logout: post-clear verification could not read the cookie jar for {} \u{2014} the clear cannot be confirmed and must not be reported as successful ({})",
            unconfirmed.join(", "),
            residual_per_host.join(", ")
        )));
    }
    ctx.log(
        Level::Info,
        &format!(
            "Legendary logout: post-clear verification \u{2014} {residual_total} Epic-owned cookie(s) remain across {host_count} domain(s) \u{2014} {}",
            residual_per_host.join(", ")
        ),
    );
    if residual_total > 0 {
        return Err(StepError::Failed(format!(
            "Legendary logout: post-clear verification found {residual_total} Epic-owned cookie(s) still present after the clear reported success ({}) \u{2014} the clear did not hold",
            residual_per_host.join(", ")
        )));
    }
    Ok(())
}
