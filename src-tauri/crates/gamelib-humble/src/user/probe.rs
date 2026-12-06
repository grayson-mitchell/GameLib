//! The session probe, the health check, user details and `is_logged_in` (D-17).
//!
//! `probe_session` reads the stored session ONCE through the three-state read under a never-secret
//! trigger label and decides from `session-status`. It writes nothing and pushes nothing: applying the
//! verdict is `sign_in::apply_verdict`'s. It never reads the CSRF slot and never opens a window (a
//! boot-time probe must not): the CSRF backfill stays in [`check_health_and_flag_expiry`].
//!
//! Only an anonymous (or ended) session is `expired`. An unreadable read is never evidence of absence,
//! and an absent slot behind a connected flag is not proof of expiry either, so both are `unknown` and
//! no request is made. A failed request, a 403 and an unrecognised answer are `unknown` too.

use serde_json::{json, Value};

use super::sign_in::push_auth_state;
use super::HUMBLE_COOKIE_HOST;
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

/// `probeSession`: the three-state outcome, never an error.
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
        Ok(SessionStatus::Authenticated) => ProbeOutcome::Healthy,
        Ok(SessionStatus::Unknown) => ProbeOutcome::Unknown,
        Err(_) => {
            // A transient failure (an offline start): health is unknown. A word only, never the cookie.
            ctx.warn("Humble sign-in probe failed (transient, health unknown)");
            ProbeOutcome::Unknown
        }
    }
}

/// `checkHealthAndFlagExpiry`: the probe, plus its original effects on top: an `expired` outcome flags
/// `expired` and pushes the cookie-free state, and a healthy session with no stored CSRF token backfills
/// it through a hidden window.
///
/// A 403 is Humble's own backoff signal, not a re-login trigger: it is `unknown`, so nothing changes.
pub async fn check_health_and_flag_expiry(ctx: &HumbleCtx) -> ProbeOutcome {
    let outcome = probe_session(ctx, ProbeTrigger::HealthCheck).await;
    if outcome == ProbeOutcome::Expired {
        if set_config_flag(ctx, ConfigFlag::Expired, true).is_err() {
            ctx.warn("Humble health check: the expired flag could not be written");
        }
        push_auth_state(ctx, true);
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
