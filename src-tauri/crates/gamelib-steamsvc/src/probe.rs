//! The Steam boot sign-in probe (Phase 90, STM-02): a copy of `SteamUser.probeCredentialPresence`
//! (`steam/user.ts`), replayed against `tests/fixtures/golden/probe`.
//!
//! The probe is a keyring read and nothing else. It never opens a CM connection (D-21): presence of the
//! refresh token is the whole question, and a connection would cost a network round trip and could log the
//! account on at boot. It returns an outcome only; applying it is the sign-in probe owner's pass, reached
//! through [`SignInChange::Verdict`](crate::ports::SignInChange::Verdict).
//!
//! - A signed-out account answers `unknown` BEFORE the `boot-probe` trigger is noted, so it never unlocks the
//!   keyring gate and never reads the keyring.
//! - A signed-in account notes `boot-probe` (a deliberate, sticky trigger) and reads the Steam slot once
//!   through the SAME [`CachedToken`] the first Refresh reads through, so the boot probe and the first Refresh
//!   are one Keychain read (Open Question 7): a second probe is served from the cache or the failure memo.
//! - `present` is `healthy`; `absent` (a successful read that found the slot empty) is `expired`; `unreadable`
//!   (a timeout or a Keychain denial) is `unknown`, because an unreadable store is not evidence of absence
//!   (P1, 260822-vov).
//!
//! The TypeScript caught a thrown read as `unknown`; [`CachedToken::read`] is total (a failing source is an
//! `Unreadable` outcome), so there is nothing to catch here and the same case lands on `unknown`.

use gamelib_store::json::Json;

use crate::ports::{ConfigPort, Outcome};
use crate::token::{CachedToken, TokenOutcome};
use crate::trigger::{AuthTriggerState, SteamAuthTrigger};

/// What the boot probe answers: the three words of the TS `SignInProbeOutcome`.
pub type ProbeOutcome = Outcome;

/// The label the probe's keyring read carries.
const PROBE_TRIGGER: SteamAuthTrigger = SteamAuthTrigger::BootProbe;

/// `Boolean(configStore.get_nodefault('isLoggedIn'))`: JavaScript truthiness over the stored value, so an
/// absent key, `false`, `null`, `0` and `""` are signed out.
pub fn is_logged_in(config: &dyn ConfigPort) -> bool {
    match config.get("isLoggedIn") {
        None | Some(Json::Null) => false,
        Some(Json::Bool(flag)) => flag,
        Some(value @ Json::Num(_)) => value.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Json::Str(text)) => !text.is_empty(),
        Some(Json::Arr(_) | Json::Obj(_)) => true,
    }
}

/// The map from what a read answered to a verdict.
fn verdict_of(outcome: &TokenOutcome) -> ProbeOutcome {
    match outcome {
        TokenOutcome::Present(_) => Outcome::Healthy,
        TokenOutcome::Absent => Outcome::Expired,
        TokenOutcome::Unreadable(_) => Outcome::Unknown,
    }
}

/// `probeCredentialPresence`: reads `isLoggedIn` through `config` first, and only for a signed-in account
/// notes `boot-probe` on `trigger` and reads the token once through `token`.
pub async fn probe_credential_presence(
    config: &dyn ConfigPort,
    trigger: &AuthTriggerState,
    token: &CachedToken,
) -> ProbeOutcome {
    if !is_logged_in(config) {
        return Outcome::Unknown;
    }
    trigger.note(PROBE_TRIGGER);
    verdict_of(&token.read(PROBE_TRIGGER.as_str()).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::TokenFailure;

    #[test]
    fn the_verdict_map_is_present_healthy_absent_expired_unreadable_unknown() {
        assert_eq!(
            verdict_of(&TokenOutcome::Present("fake-refresh-token-0001".into())),
            Outcome::Healthy
        );
        assert_eq!(verdict_of(&TokenOutcome::Absent), Outcome::Expired);
        for reason in [TokenFailure::Timeout, TokenFailure::Unavailable] {
            assert_eq!(
                verdict_of(&TokenOutcome::Unreadable(reason)),
                Outcome::Unknown,
                "an unreadable store is not a signed-out signal"
            );
        }
    }

    struct Flag(Option<Json>);

    impl ConfigPort for Flag {
        fn get(&self, key: &str) -> Option<Json> {
            assert_eq!(key, "isLoggedIn");
            self.0.clone()
        }
        fn set(&self, _key: &str, _value: Json) -> Result<(), String> {
            Err("read-only".to_string())
        }
        fn delete(&self, _key: &str) -> Result<(), String> {
            Err("read-only".to_string())
        }
    }

    #[test]
    fn is_logged_in_is_javascript_truthiness() {
        assert!(!is_logged_in(&Flag(None)));
        assert!(!is_logged_in(&Flag(Some(Json::Null))));
        assert!(!is_logged_in(&Flag(Some(Json::Bool(false)))));
        assert!(!is_logged_in(&Flag(Some(Json::Str(String::new())))));
        assert!(is_logged_in(&Flag(Some(Json::Bool(true)))));
        assert!(is_logged_in(&Flag(Some(Json::Str("yes".into())))));
    }
}
