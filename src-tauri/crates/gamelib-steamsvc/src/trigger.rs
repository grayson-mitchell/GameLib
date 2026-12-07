//! The Steam auth trigger (Phase 90, STM-02): the trigger label every keyring read carries, plus the one-shot
//! refresh logon grant. A copy of `createSteamAuthTrigger` (`steam/authTrigger.ts`, deleted in 90-18), replayed
//! against `tests/fixtures/golden/trigger`.
//!
//! Two pieces of state, behind one mutex:
//!
//! - the label: the most recent trigger noted, which a keyring read reports in its log line (a label only,
//!   never a token). Every note moves it, a `startup` note included, so it names the latest trigger, not the
//!   first deliberate one. `reset` drops it;
//! - the one-shot grant: what the next Refresh may do. Only an explicit Refresh or a sign-in dispatch arms it,
//!   and the Refresh consumes it as its first statement, so a grant armed by the dispatch that triggered a
//!   Refresh is consumed by THAT Refresh and by no other.
//!
//! The TypeScript also kept a sticky keyring-unlock latch (`isSteamAuthUnlocked`). Phase 54 stopped it deciding
//! whether a Refresh may log on and nothing else read it, so quick 261205-2aj deleted it (todo
//! `2026-12-02-steam-keyring-unlock-latch-has-no-reader`). The trigger, probe and sign-out goldens lost their
//! `unlocked` member, and `note` lost the transition flag it returned.
//!
//! A renderer-supplied origin string decides whether a Refresh may log on, so the mapping is an explicit
//! allowlist (a `match` on the seven origins): everything else, the empty string, `__proto__` and
//! `constructor` included, is [`SteamAuthTrigger::Startup`], the least-privileged outcome: it arms no grant. The
//! TypeScript needed an own-property guard because its table inherited from `Object.prototype`; here the guard
//! is structural. `boot-probe` is backend-only and unreachable from any origin (T-49-16). A named non-Steam
//! runner never moves the label or arms a grant (T-d61-03).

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

    /// `noteSteamAuthTrigger`: records `trigger` as the label; every trigger moves it, `startup` included. It
    /// returns nothing: the TypeScript returned the latch's locked-to-unlocked transition, and nothing read it
    /// (see the module doc).
    pub fn note(&self, trigger: SteamAuthTrigger) {
        self.state().last = Some(trigger);
    }

    /// `currentTriggerLabel`: the most recent trigger noted, `startup` while none has been or since `reset`. It
    /// is a log label only. It does not say which trigger was the first deliberate one, and nothing needs it to.
    pub fn current_label(&self) -> &'static str {
        self.state()
            .last
            .unwrap_or(SteamAuthTrigger::Startup)
            .as_str()
    }

    /// `resetSteamAuthTrigger`: drops the label and any armed grant, so a signed-out session leaves nothing
    /// behind for whichever account signs in next.
    pub fn reset(&self) {
        let mut st = self.state();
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
    fn a_named_non_steam_runner_never_arms_or_labels() {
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
        assert_eq!(state.current_label(), "startup");
    }

    #[test]
    fn the_label_follows_the_latest_note_and_the_boot_probe_grants_no_logon() {
        let state = AuthTriggerState::new();
        state.note(SteamAuthTrigger::BootProbe);
        assert_eq!(state.current_label(), "boot-probe");
        state.note(SteamAuthTrigger::Startup);
        assert_eq!(state.current_label(), "startup");
        assert_eq!(state.consume_grant(), None);
    }
}
