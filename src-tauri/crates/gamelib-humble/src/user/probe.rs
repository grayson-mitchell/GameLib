//! The session probe, the health check, user details and `is_logged_in` (D-17).
//!
//! `probe_session` reads the stored session ONCE through the three-state read under a never-secret
//! trigger label and decides from `session-status` (the vault stage). It writes nothing and pushes
//! nothing: applying the verdict is `sign_in::apply_verdict`'s. It never reads the CSRF slot and never
//! opens a login window (a boot-time probe must not): the CSRF backfill stays in
//! [`check_health_and_flag_expiry`].
//!
//! A healthy vault is not a usable session (CR-01): the sync's server-action posts run in the hidden
//! webview, which reads the WebView jar, not the vault. After a healthy vault verdict the probe opens one
//! hidden action session on the sync's own page and lets that answer decide: a signed-out open is
//! `expired`, an opened session is `healthy`, and an open that could not be measured is `unknown`. The
//! open is bounded by the shell's page timeout and settle window, cancelled by the shutdown token inside
//! `open_session`, closed on every path by its guard, and capped by the shell's two-session limit.
//!
//! Only an anonymous (or ended) session, or a signed-out action page, is `expired`. An unreadable read is
//! never evidence of absence, and an absent slot behind a connected flag is not proof of expiry either,
//! so both are `unknown` and no request is made. A failed request, a 403, an unrecognised answer and a
//! transient action-path failure are `unknown` too.

use serde_json::{json, Value};

use super::sign_in::{push_auth_state, VerdictResult};
use super::HUMBLE_COOKIE_HOST;
use crate::action::ActionError;
use crate::adapter::action_error_word;
use crate::adapter::library_action::{is_signed_out, open_session, LIBRARY_PATH};
use crate::adapter::session::{session_status_of, SessionStatus, HUMBLE_BASE_URL};
use crate::ctx::HumbleCtx;
use crate::secrets::{HumbleSlot, SecretRead};
use crate::stores::{load_config, set_config_flag, ConfigFlag};

/// What a probe decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeOutcome {
    Healthy,
    Expired,
    Unknown,
}

impl ProbeOutcome {
    pub fn word(self) -> &'static str {
        match self {
            ProbeOutcome::Healthy => "healthy",
            ProbeOutcome::Expired => "expired",
            ProbeOutcome::Unknown => "unknown",
        }
    }
}

/// Why a probe reads the secret: the label the read carries (a log line and the failure memo name it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeTrigger {
    /// The boot probe.
    BootProbe,
    /// The retained health check.
    HealthCheck,
}

impl ProbeTrigger {
    /// The label, a fixed word.
    pub fn word(self) -> &'static str {
        match self {
            ProbeTrigger::BootProbe => "boot-probe",
            ProbeTrigger::HealthCheck => "humble-health-check",
        }
    }

    /// The trigger a caller named; anything else is refused.
    pub fn parse(word: &str) -> Option<ProbeTrigger> {
        match word {
            "boot-probe" => Some(ProbeTrigger::BootProbe),
            "humble-health-check" => Some(ProbeTrigger::HealthCheck),
            _ => None,
        }
    }
}

/// `probeSession`: the three-state outcome, never an error. The vault stage reads `session-status`; a
/// healthy answer is then confirmed on the action path the sync uses ([`action_path_outcome`]).
pub async fn probe_session(ctx: &HumbleCtx, trigger: ProbeTrigger) -> ProbeOutcome {
    let cookie = match ctx
        .secrets
        .read_secret(ctx, HumbleSlot::Session, trigger.word())
        .await
    {
        SecretRead::Present(value) => value,
        SecretRead::Absent | SecretRead::Unavailable(_) => return ProbeOutcome::Unknown,
    };
    if cookie.is_empty() {
        return ProbeOutcome::Unknown;
    }
    match session_status_of(ctx, &cookie).await {
        Ok(SessionStatus::Anonymous | SessionStatus::Expired) => ProbeOutcome::Expired,
        Ok(SessionStatus::Authenticated) => action_path_outcome(ctx).await,
        Ok(SessionStatus::Unknown) => ProbeOutcome::Unknown,
        Err(_) => {
            // A transient failure (an offline start): health is unknown. A word only, never the cookie.
            ctx.warn("Humble sign-in probe failed (transient, health unknown)");
            ProbeOutcome::Unknown
        }
    }
}

/// The second stage of the probe: opens one action session on `/home/library` (the same open the sync
/// makes, so the probe measures the sync's own path and the WebView jar it reads) and maps the answer.
/// The session is closed at once, by its guard.
///
/// Only a signed-out open reads `expired`. A context with no webview (`Unavailable`: a headless run) keeps
/// the vault verdict. Any other failure is transient and reads `unknown`, which never latches and never
/// clears a flag (T-94-79). Words only are logged, never a URL or a cookie.
async fn action_path_outcome(ctx: &HumbleCtx) -> ProbeOutcome {
    match open_session(ctx, LIBRARY_PATH).await {
        Ok(guard) => {
            drop(guard);
            ProbeOutcome::Healthy
        }
        Err(e) if is_signed_out(&e) => {
            ctx.warn("Humble sign-in probe: the action path is signed out, health expired");
            ProbeOutcome::Expired
        }
        Err(ActionError::Unavailable) => ProbeOutcome::Healthy,
        Err(e) => {
            ctx.warn(&format!(
                "Humble sign-in probe: the action path could not be measured ({}), health unknown",
                action_error_word(&e)
            ));
            ProbeOutcome::Unknown
        }
    }
}

/// Which path reported a session the Humble site no longer honours: a word in the log line, nothing more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpiryOrigin {
    /// The library sync (its discovery or its hidden action page).
    Sync,
    /// A key reveal answered session-expired.
    Reveal,
    /// The retained health check's probe.
    HealthCheck,
}

impl ExpiryOrigin {
    /// The word the log line carries, a fixed word.
    pub fn word(self) -> &'static str {
        match self {
            ExpiryOrigin::Sync => "sync",
            ExpiryOrigin::Reveal => "reveal",
            ExpiryOrigin::HealthCheck => "health-check",
        }
    }
}

/// Latches the stored `expired` flag and pushes the display-safe `humbleAuthState` for a session some
/// operation found unusable. The one place that does it (CR-01): the sync's discovery arm, the
/// reveal's session-expired path and the health check all end here, so the renderer's expiry surfaces (the
/// "Humble Bundle session expired" notice, the Library's expired row, the Login tile) fire whichever path
/// noticed. Rust stays the only writer of the flag (D-24).
///
/// Each guard has a reason. The epoch is checked first: a sign-in or a disconnect that landed since the
/// operation began (`epoch_at_start` is captured before its first network call) makes the verdict about an
/// old session, so it applies nothing (`stale`; T-94-78). A config that does not read, or does not read
/// signed in, has no session to expire, and `push_auth_state` would claim `isLoggedIn: true` for it, so
/// nothing is written. A flag already latched is not written or pushed again. It writes the flag and
/// pushes, and touches no other store: no library, user-state or sync file is cleared on expiry.
///
/// [`latch_expired`] is the one latch routine: the sign-in probe's verdict (`sign_in::apply_verdict`) goes
/// through it too, so every path applies the same guards, the signed-in one included (IN-08).
pub fn flag_expired_and_push(
    ctx: &HumbleCtx,
    epoch_at_start: u64,
    origin: ExpiryOrigin,
) -> VerdictResult {
    let result = latch_expired(ctx, epoch_at_start);
    ctx.info(&format!(
        "Humble session expired ({}): {}",
        origin.word(),
        result.word()
    ));
    result
}

pub(super) fn latch_expired(ctx: &HumbleCtx, epoch_at_start: u64) -> VerdictResult {
    if !ctx.sign_in.is_current(epoch_at_start) {
        return VerdictResult::Stale;
    }
    // A config file this host cannot read is never overwritten.
    let Some(config) = load_config(ctx).ok() else {
        ctx.warn("Humble session expired: the config store is unreadable");
        return VerdictResult::Unchanged;
    };
    if !config.is_logged_in || config.expired == Some(true) {
        return VerdictResult::Unchanged;
    }
    if set_config_flag(ctx, ConfigFlag::Expired, true).is_err() {
        ctx.warn("Humble session expired: the expired flag could not be written");
        return VerdictResult::Unchanged;
    }
    push_auth_state(ctx, true);
    VerdictResult::Latched
}

/// `checkHealthAndFlagExpiry`: the probe, plus its original effects on top: an `expired` outcome flags
/// `expired` and pushes the cookie-free state (through [`flag_expired_and_push`], fenced by an epoch
/// captured before the probe), and a healthy session with no stored CSRF token backfills it through a
/// hidden window.
///
/// A 403 is Humble's own backoff signal, not a re-login trigger: it is `unknown`, so nothing changes.
pub async fn check_health_and_flag_expiry(ctx: &HumbleCtx) -> ProbeOutcome {
    let epoch = ctx.sign_in.capture();
    let outcome = probe_session(ctx, ProbeTrigger::HealthCheck).await;
    if outcome == ProbeOutcome::Expired {
        flag_expired_and_push(ctx, epoch, ExpiryOrigin::HealthCheck);
    }
    if outcome == ProbeOutcome::Healthy && ctx.secrets.get(ctx, HumbleSlot::Csrf).await.is_empty() {
        backfill_csrf(ctx).await;
    }
    outcome
}

/// The CSRF backfill of a healthy session: a hidden window on the Humble origin, `csrf_cookie` read
/// through it and stored, the window closed on every path. Best effort: it never blocks the health check.
/// The value is never logged.
async fn backfill_csrf(ctx: &HumbleCtx) {
    let Some(window) = ctx.login.clone() else {
        ctx.warn("Humble csrf backfill: no login window is wired");
        return;
    };
    let opened = window
        .open(HUMBLE_BASE_URL.to_string(), false, ctx.login_user_agent())
        .await;
    let label = match opened {
        Ok(label) => label,
        Err(_) => {
            ctx.warn("Humble csrf_cookie backfill failed (non-fatal, optional)");
            return;
        }
    };
    match window
        .cookies(
            label.clone(),
            HUMBLE_COOKIE_HOST.to_string(),
            vec!["csrf_cookie".to_string()],
        )
        .await
    {
        Ok(read) => {
            let csrf = read
                .matched
                .into_iter()
                .find(|c| c.name == "csrf_cookie" && !c.value.is_empty());
            if let Some(cookie) = csrf {
                ctx.secrets
                    .store(ctx, HumbleSlot::Csrf, &cookie.value)
                    .await;
            }
        }
        Err(_) => ctx.warn("Humble csrf_cookie backfill failed (non-fatal, optional)"),
    }
    if window.close(label).await.is_err() {
        ctx.warn("Humble csrf_cookie backfill window close failed (non-fatal)");
    }
}

/// `isLoggedIn`: the stored `isLoggedIn` flag (`false` for a config this host cannot read).
pub fn is_logged_in(ctx: &HumbleCtx) -> bool {
    load_config(ctx).ok().is_some_and(|c| c.is_logged_in)
}

/// `getUserDetails`: `userData` as the store holds it (`{ username }`), `null` when there is none (never
/// a default).
pub fn get_user_details(ctx: &HumbleCtx) -> Value {
    match load_config(ctx).ok().and_then(|c| c.username) {
        Some(username) => json!({ "username": username }),
        None => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trigger_is_one_of_the_two_labels_and_nothing_else() {
        assert_eq!(
            ProbeTrigger::parse("boot-probe"),
            Some(ProbeTrigger::BootProbe)
        );
        assert_eq!(
            ProbeTrigger::parse("humble-health-check"),
            Some(ProbeTrigger::HealthCheck)
        );
        assert_eq!(ProbeTrigger::parse("anything else"), None);
        assert_eq!(ProbeTrigger::BootProbe.word(), "boot-probe");
    }
}
