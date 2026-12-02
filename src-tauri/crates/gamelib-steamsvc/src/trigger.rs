//! The Steam auth trigger (Phase 90, STM-02): the keyring deferral gate, the trigger label every keyring read
//! carries, and the one-shot refresh logon grant. A copy of `createSteamAuthTrigger`
//! (`steam/authTrigger.ts`), replayed against `tests/fixtures/golden/trigger`.
//!
//! Three pieces of state, behind one mutex:
//!
//! - the sticky latch: once a deliberate trigger has been noted the gate is unlocked for the life of the
//!   process (`reset` relocks it, on sign-out). The latch has NO production reader today (RESEARCH Headline 9,
//!   D-18): Phase 54 stopped it deciding whether a refresh may log on, and `is_unlocked` is ported for parity
//!   and filed as a todo;
//! - the label: the most recent trigger noted, which a keyring read reports in its log line (a label only,
//!   never a token);
//! - the one-shot grant: what the next Refresh may do. Only an explicit Refresh or a sign-in dispatch arms it,
//!   and the Refresh consumes it as its first statement, so a grant armed by the dispatch that triggered a
//!   Refresh is consumed by THAT Refresh and by no other.
//!
//! A renderer-supplied origin string decides whether a Refresh may log on, so the mapping is an explicit
//! allowlist (a `match` on the seven origins): everything else, the empty string, `__proto__` and
//! `constructor` included, is [`SteamAuthTrigger::Startup`], the locked, least-privileged outcome. The
//! TypeScript needed an own-property guard because its table inherited from `Object.prototype`; here the guard
//! is structural. `boot-probe` is backend-only and unreachable from any origin (T-49-16). A named non-Steam
//! runner never arms or unlocks anything (T-d61-03).

use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

/// What can drive a Steam keyring read. `Startup` is the only non-deliberate value: everything else names a
/// deliberate Steam user action or, for `BootProbe`, the deliberate boot sign-in probe. Serialised as the TS
/// strings (`startup`, `user-refresh`, `game-page`, `user-install`, `user-play`, `login`, `boot-probe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SteamAuthTrigger {
    Startup,
    UserRefresh,
    GamePage,
    UserInstall,
    UserPlay,
    Login,
    BootProbe,
}

impl SteamAuthTrigger {
    /// The TS string, the label a log line carries.
    pub fn as_str(self) -> &'static str {
        match self {
            SteamAuthTrigger::Startup => "startup",
            SteamAuthTrigger::UserRefresh => "user-refresh",
            SteamAuthTrigger::GamePage => "game-page",
            SteamAuthTrigger::UserInstall => "user-install",
            SteamAuthTrigger::UserPlay => "user-play",
            SteamAuthTrigger::Login => "login",
            SteamAuthTrigger::BootProbe => "boot-probe",
        }
    }

    /// The trigger a label names, `None` for anything else.
    pub fn from_label(label: &str) -> Option<SteamAuthTrigger> {
        [
            SteamAuthTrigger::Startup,
            SteamAuthTrigger::UserRefresh,
            SteamAuthTrigger::GamePage,
            SteamAuthTrigger::UserInstall,
            SteamAuthTrigger::UserPlay,
            SteamAuthTrigger::Login,
            SteamAuthTrigger::BootProbe,
        ]
        .into_iter()
        .find(|trigger| trigger.as_str() == label)
    }

    /// Every trigger except `Startup` unlocks the gate.
    fn is_deliberate(self) -> bool {
        self != SteamAuthTrigger::Startup
    }
}

/// What the one next Refresh may do about logging on (`SteamRefreshLogonGrant`). `StoreExit` is an inferred,
/// automatic Refresh (leaving the in-app Steam store): it may log on if Mac Steam goes offline by itself, but
/// never escalates to the guided Go Offline step, so it is never mapped to `UserRefresh`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RefreshLogonGrant {
    UserRefresh,
    Login,
    StoreExit,
}

impl RefreshLogonGrant {
    /// The TS string.
    pub fn as_str(self) -> &'static str {
        match self {
            RefreshLogonGrant::UserRefresh => "user-refresh",
            RefreshLogonGrant::Login => "login",
            RefreshLogonGrant::StoreExit => "store-exit",
        }
    }
}

/// The origin of an inferred Refresh: it grants [`RefreshLogonGrant::StoreExit`] instead of `UserRefresh`.
const STORE_EXIT_ORIGIN: &str = "steam-store-exit";

/// Maps a renderer-supplied `refreshLibrary` origin to a trigger. An allowlist, never a denylist: only these
/// seven origins are deliberate, and a missing, unrecognised or newly added origin is `Startup`. `mount`,
/// `push`, `game-status`, `nav-tabs-games-tab` and `login-screen` are automatic or navigation origins and are
/// deliberately not listed. `BootProbe` is not reachable from here (T-49-16).
pub fn map_refresh_origin_to_trigger(origin: Option<&str>) -> SteamAuthTrigger {
    match origin {
        Some(
            "action-icons-refresh-button"
            | "redeem-steam-key"
            | "steam-sync-notice-retry"
            | "clear-cache"
            | STORE_EXIT_ORIGIN,
        ) => SteamAuthTrigger::UserRefresh,
        Some("login-success" | "steam-login") => SteamAuthTrigger::Login,
        _ => SteamAuthTrigger::Startup,
    }
}

/// Maps a renderer origin to the one-shot logon grant it arms: the trigger's grant, except the inferred store
/// exit gets the non-escalating `StoreExit`. `None` when the origin grants no logon (`game-page`, `user-play`,
/// `user-install` and `boot-probe` never do: installs acquire their own lease).
pub fn map_refresh_origin_to_logon_grant(origin: Option<&str>) -> Option<RefreshLogonGrant> {
    match map_refresh_origin_to_trigger(origin) {
        SteamAuthTrigger::UserRefresh if origin == Some(STORE_EXIT_ORIGIN) => {
            Some(RefreshLogonGrant::StoreExit)
        }
        SteamAuthTrigger::UserRefresh => Some(RefreshLogonGrant::UserRefresh),
        SteamAuthTrigger::Login => Some(RefreshLogonGrant::Login),
        _ => None,
    }
}

#[derive(Default)]
struct Inner {
    pending_grant: Option<RefreshLogonGrant>,
    unlocked: bool,
    last: Option<SteamAuthTrigger>,
}

/// The auth trigger of one boot. Share one instance (an `Arc`) between the Refresh, the sign-in and the boot
/// probe. Never persisted.
#[derive(Default)]
pub struct AuthTriggerState {
    inner: Mutex<Inner>,
}

impl AuthTriggerState {
    pub fn new() -> AuthTriggerState {
        AuthTriggerState::default()
    }

    fn state(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `noteSteamAuthTrigger`: records `trigger`. When it is deliberate and the gate was locked this is the
    /// locked-to-unlocked transition: the gate is unlocked (sticky) and `true` is returned. A later deliberate
    /// note, or any `Startup` note, returns `false`.
    pub fn note(&self, trigger: SteamAuthTrigger) -> bool {
        let mut st = self.state();
        st.last = Some(trigger);
        if !trigger.is_deliberate() || st.unlocked {
            return false;
        }
        st.unlocked = true;
        true
    }

    /// `isSteamAuthUnlocked`. Sticky until [`AuthTriggerState::reset`]. No production reader (see the module
    /// doc).
    pub fn is_unlocked(&self) -> bool {
        self.state().unlocked
    }

    /// `currentTriggerLabel`: the most recent trigger noted, `startup` while none has been. A log label only.
    pub fn current_label(&self) -> &'static str {
        self.state()
            .last
            .unwrap_or(SteamAuthTrigger::Startup)
            .as_str()
    }

    /// `resetSteamAuthTrigger`: relocks the gate and drops the label and any armed grant, so a signed-out
    /// session leaves nothing behind for whichever account signs in next.
    pub fn reset(&self) {
        let mut st = self.state();
        st.unlocked = false;
        st.last = None;
        st.pending_grant = None;
    }

    /// `consumeSteamRefreshLogonGrant`: returns and clears the armed grant. The Refresh calls it as its first
    /// statement.
    pub fn consume_grant(&self) -> Option<RefreshLogonGrant> {
        self.state().pending_grant.take()
    }

    /// `noteRefreshTrigger`: notes the trigger a `refreshLibrary` dispatch implies, and arms its grant, but
    /// ONLY when the dispatch is Steam-inclusive: `runner` is `steam`, `all`, or absent (the three shapes the
    /// library managers' fan-out already sends to Steam). A named non-Steam runner is a no-op, and the match is
    /// case-sensitive, as the TS comparison was (T-d61-03).
    pub fn note_refresh_trigger(&self, runner: Option<&str>, origin: Option<&str>) {
        if !matches!(runner, None | Some("steam" | "all")) {
            return;
        }
        self.note(map_refresh_origin_to_trigger(origin));
        if let Some(grant) = map_refresh_origin_to_logon_grant(origin) {
            self.state().pending_grant = Some(grant);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prototype_chain_names_are_startup_not_a_trigger() {
        for name in [
            "__proto__",
            "constructor",
            "toString",
            "hasOwnProperty",
            "valueOf",
            "__defineGetter__",
            "",
        ] {
            assert_eq!(
                map_refresh_origin_to_trigger(Some(name)),
                SteamAuthTrigger::Startup,
                "{name:?}"
            );
            assert_eq!(map_refresh_origin_to_logon_grant(Some(name)), None);
        }
        assert_eq!(
            map_refresh_origin_to_trigger(None),
            SteamAuthTrigger::Startup
        );
    }

    #[test]
    fn exactly_seven_origins_are_deliberate() {
        let origins = [
            ("action-icons-refresh-button", SteamAuthTrigger::UserRefresh),
            ("redeem-steam-key", SteamAuthTrigger::UserRefresh),
            ("steam-sync-notice-retry", SteamAuthTrigger::UserRefresh),
            ("clear-cache", SteamAuthTrigger::UserRefresh),
            ("steam-store-exit", SteamAuthTrigger::UserRefresh),
            ("login-success", SteamAuthTrigger::Login),
            ("steam-login", SteamAuthTrigger::Login),
        ];
        for (origin, trigger) in origins {
            assert_eq!(map_refresh_origin_to_trigger(Some(origin)), trigger);
        }
        // Automatic and navigation origins stay locked, and `boot-probe` is no origin at all.
        for origin in [
            "mount",
            "push",
            "game-status",
            "nav-tabs-games-tab",
            "login-screen",
            "boot-probe",
            "user-refresh",
            "login",
        ] {
            assert_eq!(
                map_refresh_origin_to_trigger(Some(origin)),
                SteamAuthTrigger::Startup,
                "{origin}"
            );
        }
    }

    #[test]
    fn the_store_exit_grant_never_escalates_to_user_refresh() {
        assert_eq!(
            map_refresh_origin_to_logon_grant(Some("steam-store-exit")),
            Some(RefreshLogonGrant::StoreExit)
        );
        assert_eq!(
            map_refresh_origin_to_logon_grant(Some("clear-cache")),
            Some(RefreshLogonGrant::UserRefresh)
        );
        assert_eq!(
            map_refresh_origin_to_logon_grant(Some("steam-login")),
            Some(RefreshLogonGrant::Login)
        );
    }

    #[test]
    fn a_trigger_serialises_as_its_ts_string_and_round_trips() {
        for trigger in [
            SteamAuthTrigger::Startup,
            SteamAuthTrigger::UserRefresh,
            SteamAuthTrigger::GamePage,
            SteamAuthTrigger::UserInstall,
            SteamAuthTrigger::UserPlay,
            SteamAuthTrigger::Login,
            SteamAuthTrigger::BootProbe,
        ] {
            let json = serde_json::to_string(&trigger).unwrap();
            assert_eq!(json, format!("\"{}\"", trigger.as_str()));
            assert_eq!(
                SteamAuthTrigger::from_label(trigger.as_str()),
                Some(trigger)
            );
        }
        assert_eq!(SteamAuthTrigger::from_label("nope"), None);
        for grant in [
            RefreshLogonGrant::UserRefresh,
            RefreshLogonGrant::Login,
            RefreshLogonGrant::StoreExit,
        ] {
            assert_eq!(
                serde_json::to_string(&grant).unwrap(),
                format!("\"{}\"", grant.as_str())
            );
        }
    }

    #[test]
    fn a_named_non_steam_runner_never_arms_or_unlocks() {
        let state = AuthTriggerState::new();
        for runner in [
            "gog",
            "legendary",
            "nile",
            "sideload",
            "humble",
            "Steam",
            "ALL",
        ] {
            state.note_refresh_trigger(Some(runner), Some("action-icons-refresh-button"));
        }
        assert!(!state.is_unlocked());
        assert_eq!(state.consume_grant(), None);
        assert_eq!(state.current_label(), "startup");
    }

    #[test]
    fn a_grant_is_consumed_once_and_a_reset_drops_it() {
        let state = AuthTriggerState::new();
        state.note_refresh_trigger(Some("steam"), Some("login-success"));
        assert_eq!(state.consume_grant(), Some(RefreshLogonGrant::Login));
        assert_eq!(state.consume_grant(), None);
        state.note_refresh_trigger(None, Some("action-icons-refresh-button"));
        state.reset();
        assert_eq!(state.consume_grant(), None);
        assert!(!state.is_unlocked());
        assert_eq!(state.current_label(), "startup");
    }

    #[test]
    fn the_boot_probe_latch_is_sticky_and_grants_no_logon() {
        let state = AuthTriggerState::new();
        assert!(state.note(SteamAuthTrigger::BootProbe));
        assert!(!state.note(SteamAuthTrigger::BootProbe));
        assert!(!state.note(SteamAuthTrigger::Startup));
        assert!(state.is_unlocked(), "a later startup note does not relock");
        assert_eq!(state.current_label(), "startup");
        assert_eq!(state.consume_grant(), None);
    }
}
