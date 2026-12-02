//! The CM session policy (Phase 90, STM-02, D-10): a port of `SteamUser`'s session half, `RustCmSession` and
//! `logonVerdict` (`steam/user.ts`, `steam/rustSession.ts`, `steam/logonVerdict.ts`), replayed against
//! `tests/fixtures/golden/session`.
//!
//! What lives here is the POLICY: whether an acquire may run at all (`shutting-down`, `not-signed-in`), what the
//! stored token says (`token-unreadable`, `token-absent`), what a refused logon means (`logon-rejected`, and the
//! `expired` verdict when the CM refused the credential itself), and the two fences that stop a logon from
//! outliving the account or the app (the sign-out generation and the shutdown flag). The session itself (logon,
//! the Mac Steam wrap, lease counting, idle close) is `gamelib-steamcm`'s, reached through [`CmPort`].
//!
//! What stays TypeScript: the lease TABLE. `getClient()`, the live lease client and the `release` closure belong to
//! the shim (90-16) that wraps this policy; a lease is just a number here. [`SessionPolicy`] still remembers which
//! lease ids it handed out and has not seen released, so a double release is one CM call.
//!
//! State (all in-process, none persisted): shutting-down, the sign-out generation, the last logon failure, the
//! Rust sign-in epoch and the signed-out marker. The epoch is the fence of P-10: it is captured when an acquire
//! starts (not only when a logon does), bumped by [`SessionPolicy::note_signed_in`] and
//! [`SessionPolicy::sign_out_fence`], and a verdict the acquire produces is sent as a [`SignInChange::Verdict`]
//! only when the epoch is still the one it started under. The marker says a sign-out began and no sign-in has
//! completed since: a stored-token acquire that starts meanwhile is refused as `not-signed-in`. A verdict leaves
//! as a one-way change to the [`SignInSink`], never a call into TypeScript (D-04).
//!
//! The policy SENDS verdicts and writes no config key. The sign-in probe owner (`applySignInVerdict`) alone sets
//! and clears `credentialsMissing`, records and publishes. A write by the policy beside its own verdict would
//! break the path: the owner compares the verdict with the flag, a flag that is already set answers `unchanged`,
//! and `unchanged` publishes nothing.
//!
//! Secret hygiene (T-28-04): the refresh token is read, handed to [`CmPort::session_acquire`] and dropped. It is
//! in no reply, no `Debug` output and no log line; a log line names the reason and the refusal only.
//!
//! Shutdown contract (D-19): the crate spawns nothing and blocks nothing. A logon in flight holds a
//! `gamelib_core::shutdown::global()` registrant for exactly the logon's await, and an acquire refuses with
//! `shutting-down` once the token is cancelled.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::shutdown;
use serde_json::{json, Value};

use crate::configure::ConfigureGate;
use crate::ports::{CmPort, ConfigPort, Outcome, SignInChange, SignInSink};
use crate::probe::is_logged_in;
use crate::token::{failure_word, CachedToken, TokenOutcome};
use crate::trigger::AuthTriggerState;

/// The EResults with which the CM refuses the credential itself (the TS `CREDENTIAL_REFUSAL_ERESULTS`):
/// InvalidPassword, AccessDenied, Revoked, Expired, AccountLogonDenied.
pub const CREDENTIAL_REFUSAL_ERESULTS: [i64; 5] = [5, 15, 26, 27, 63];

/// The same five by name, for a failure that carries no number (the TS `CREDENTIAL_REFUSAL_NAMES`).
pub const CREDENTIAL_REFUSAL_NAMES: [&str; 5] = [
    "InvalidPassword",
    "AccessDenied",
    "Revoked",
    "Expired",
    "AccountLogonDenied",
];

/// `isCredentialRefusal`: true when the CM refused the stored credential itself, not the connection. A numeric
/// `eresult` decides alone (the name is ignored when a number is present, as in the TS); without one the name
/// does.
pub fn is_credential_refusal(message: &str, eresult: Option<i64>) -> bool {
    match eresult {
        Some(n) => CREDENTIAL_REFUSAL_ERESULTS.contains(&n),
        None => CREDENTIAL_REFUSAL_NAMES.contains(&message),
    }
}

/// Why an acquire gave no lease: the six words of the TS `AuthSessionRefusal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcquireRefusal {
    ShuttingDown,
    NotSignedIn,
    TokenUnreadable,
    TokenAbsent,
    LogonRejected,
    ClientNotReady,
}

impl AcquireRefusal {
    /// The wire word, the TS string.
    pub fn as_str(self) -> &'static str {
        match self {
            AcquireRefusal::ShuttingDown => "shutting-down",
            AcquireRefusal::NotSignedIn => "not-signed-in",
            AcquireRefusal::TokenUnreadable => "token-unreadable",
            AcquireRefusal::TokenAbsent => "token-absent",
            AcquireRefusal::LogonRejected => "logon-rejected",
            AcquireRefusal::ClientNotReady => "client-not-ready",
        }
    }

    /// The refusal the CM facade reported. A word this policy does not know is `client-not-ready`, the word the
    /// TS gave a refusal with no field.
    fn from_wire(word: &str) -> AcquireRefusal {
        match word {
            "shutting-down" => AcquireRefusal::ShuttingDown,
            "not-signed-in" => AcquireRefusal::NotSignedIn,
            "token-unreadable" => AcquireRefusal::TokenUnreadable,
            "token-absent" => AcquireRefusal::TokenAbsent,
            "logon-rejected" => AcquireRefusal::LogonRejected,
            _ => AcquireRefusal::ClientNotReady,
        }
    }
}

/// What the CM said about a refused logon, kept until the next acquire. The TS `{ message, eresult? }`:
/// `message` is the failure kind, never a value from the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogonFailure {
    pub message: String,
    pub eresult: Option<i64>,
}

impl LogonFailure {
    /// The wire object: `{message}` or `{message, eresult}`.
    pub fn to_wire(&self) -> Value {
        match self.eresult {
            Some(n) => json!({ "message": self.message, "eresult": n }),
            None => json!({ "message": self.message }),
        }
    }

    fn is_credential_refusal(&self) -> bool {
        is_credential_refusal(&self.message, self.eresult)
    }
}

/// A lease the CM granted. `licenses` is the licence list as the CM returned it, `None` when it could not be
/// read (C1/WR-05: an unread list stays unknown, never an empty one, because a redeem verification diff counts
/// every owned package as newly added against `[]`).
#[derive(Debug, Clone, PartialEq)]
pub struct LeaseGrant {
    pub lease_id: u32,
    pub steam_id: String,
    pub licenses: Option<Value>,
}

impl LeaseGrant {
    fn licenses_wire(&self) -> Value {
        self.licenses.clone().unwrap_or(Value::Null)
    }
}

/// The answer to an acquire. Serialises to the wire shape the TS shim (90-16) receives:
/// `{ ok: true, leaseId, steamId, licenses }` (`licenses` null when unreadable) or `{ ok: false, refusal }`.
/// It carries no token, so its `Debug` output cannot either.
#[derive(Debug, Clone, PartialEq)]
pub enum AcquireReply {
    Granted(LeaseGrant),
    Refused(AcquireRefusal),
}

impl AcquireReply {
    pub fn to_wire(&self) -> Value {
        match self {
            AcquireReply::Granted(grant) => json!({
                "ok": true,
                "leaseId": grant.lease_id,
                "steamId": grant.steam_id,
                "licenses": grant.licenses_wire(),
            }),
            AcquireReply::Refused(refusal) => json!({ "ok": false, "refusal": refusal.as_str() }),
        }
    }

    pub fn is_ok(&self) -> bool {
        matches!(self, AcquireReply::Granted(_))
    }
}

impl serde::Serialize for AcquireReply {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_wire().serialize(serializer)
    }
}

#[derive(Default)]
struct PolicyState {
    /// `SteamUser.shuttingDown`: set by [`SessionPolicy::mark_shutting_down`].
    shutting_down: bool,
    /// `SteamUser.sessionGeneration`: the sign-out fence.
    generation: u64,
    /// The Rust sign-in epoch (P-10): moves on sign-in success and on sign-out.
    epoch: u64,
    /// A sign-out began and no sign-in has completed since: set by [`SessionPolicy::sign_out_fence`], cleared by
    /// [`SessionPolicy::note_signed_in`], each under the lock that bumps the epoch. `isLoggedIn` is not enough:
    /// the sign-out deletes it only after the token is gone, so an acquire that starts in between sees
    /// `isLoggedIn`, reads an empty slot and has a current epoch. This marker refuses that acquire.
    signed_out: bool,
    /// The last acquire refusal's logon failure; cleared by the next acquire and by sign-out.
    logon_failure: Option<LogonFailure>,
    /// Lease ids handed out and not yet released.
    held: HashSet<u32>,
}

fn locked(m: &Mutex<PolicyState>) -> MutexGuard<'_, PolicyState> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The registrant name a logon in flight holds.
const LOGON_REGISTRANT: &str = "steam-session-logon";

/// The session policy. Share one instance (an `Arc`) between every path that acquires: the Refresh, install,
/// redeem, sign-in and the shim.
pub struct SessionPolicy {
    cm: Arc<dyn CmPort>,
    config: Arc<dyn ConfigPort>,
    token: Arc<CachedToken>,
    trigger: Arc<AuthTriggerState>,
    sink: Arc<dyn SignInSink>,
    /// The configure gate every session-dependent CM call waits on; `None` when the caller has already
    /// configured the CM (the goldens, whose recordings hold no configure call).
    gate: Option<Arc<ConfigureGate>>,
    state: Mutex<PolicyState>,
}

impl SessionPolicy {
    pub fn new(
        cm: Arc<dyn CmPort>,
        config: Arc<dyn ConfigPort>,
        token: Arc<CachedToken>,
        trigger: Arc<AuthTriggerState>,
        sink: Arc<dyn SignInSink>,
    ) -> SessionPolicy {
        SessionPolicy {
            cm,
            config,
            token,
            trigger,
            sink,
            gate: None,
            state: Mutex::new(PolicyState::default()),
        }
    }

    /// Puts the configure gate in front of every call that opens or checks the session (`acquire`,
    /// `acquire_open`, `ensure_connected`). A call whose configure failed answers as the CM would
    /// (`client-not-ready`, `None`, `false`) and the next call retries the configure. Lease-bound calls
    /// (`licenses`, `release`) need a lease, which only a configured session hands out, so they are not gated.
    pub fn with_configure_gate(mut self, gate: Arc<ConfigureGate>) -> SessionPolicy {
        self.gate = Some(gate);
        self
    }

    /// Waits for the configure gate for `op` (a `steamcm_*` channel name); true when there is none.
    async fn admitted(&self, op: &str) -> bool {
        match &self.gate {
            Some(gate) => gate.admit(op).await,
            None => true,
        }
    }

    /// True once [`SessionPolicy::mark_shutting_down`] ran or the process-wide shutdown token was cancelled.
    pub fn is_shutting_down(&self) -> bool {
        locked(&self.state).shutting_down || shutdown::global().token().is_cancelled()
    }

    /// `releaseForShutdown`'s fence: a late acquire opens no new session.
    pub fn mark_shutting_down(&self) {
        locked(&self.state).shutting_down = true;
    }

    /// `getLogonFailure`.
    pub fn logon_failure(&self) -> Option<LogonFailure> {
        locked(&self.state).logon_failure.clone()
    }

    /// How many leases this policy has handed out and not seen released.
    pub fn held_count(&self) -> usize {
        locked(&self.state).held.len()
    }

    /// `acquireAuthenticated`: the stored-token path. See [`SessionPolicy::acquire_with_token`] for a token the
    /// caller already holds.
    pub async fn acquire(&self, reason: &str) -> AcquireReply {
        self.acquire_inner(reason, None).await
    }

    /// `acquireAuthenticatedWithToken`: logs on with `token` instead of the stored one, so it skips the
    /// signed-in check and the token read (the persona logon of sign-in, 90-11, holds a token no store has yet).
    pub async fn acquire_with_token(&self, reason: &str, token: String) -> AcquireReply {
        self.acquire_inner(reason, Some(token)).await
    }

    async fn acquire_inner(&self, reason: &str, token_override: Option<String>) -> AcquireReply {
        if self.is_shutting_down() {
            return AcquireReply::Refused(AcquireRefusal::ShuttingDown);
        }
        if token_override.is_none() && !is_logged_in(&*self.config) {
            return AcquireReply::Refused(AcquireRefusal::NotSignedIn);
        }
        // Captured BEFORE the token read: a sign-out during that await bumps the generation, and the fence
        // below must see it (WR-01). Capturing after the read let that sign-out through with the old token.
        // The signed-out marker is checked in the same lock, for a stored-token acquire only: a check before
        // this lock would let a fence in between hand the acquire a fresh epoch. A token passed in by the caller
        // (the sign-in's own persona logon) is not the old account's.
        let (epoch_at_start, generation) = {
            let st = locked(&self.state);
            if token_override.is_none() && st.signed_out {
                return AcquireReply::Refused(AcquireRefusal::NotSignedIn);
            }
            (st.epoch, st.generation)
        };
        let token = match token_override {
            Some(token) => token,
            None => match self.token.read(self.trigger.current_label()).await {
                TokenOutcome::Present(token) => token,
                TokenOutcome::Unreadable(failure) => {
                    log::warn!(
                        "Steam: refresh token read failed ({}) - this is retryable, keeping the signed-in session and NOT clearing any credentials",
                        failure_word(failure)
                    );
                    return AcquireReply::Refused(AcquireRefusal::TokenUnreadable);
                }
                TokenOutcome::Absent => {
                    log::warn!("Steam: logged in but no stored refresh token - cannot reconnect");
                    // A verdict for the owner, who sets the flag; no write here (see the module doc).
                    self.report_verdict(Outcome::Expired, epoch_at_start);
                    return AcquireReply::Refused(AcquireRefusal::TokenAbsent);
                }
            },
        };

        {
            let mut st = locked(&self.state);
            if st.generation != generation {
                // Signed out while the token read was in flight: never log on with the pre-sign-out token.
                return AcquireReply::Refused(AcquireRefusal::NotSignedIn);
            }
            st.logon_failure = None;
        }
        if !self.admitted("steamcm_session_acquire").await {
            return AcquireReply::Refused(AcquireRefusal::ClientNotReady);
        }
        // The logon is the one in-flight await: the registrant is held across it and no longer.
        let logon = {
            let _registrant = shutdown::global().register(LOGON_REGISTRANT);
            // logonId 0: the Rust session picks its own (D-18); the token is passed unchanged (D-07).
            self.cm.session_acquire(token, reason.to_string(), 0).await
        };
        let reply = match logon {
            Ok(reply) => reply,
            Err(_) => {
                log::warn!("Steam: the Rust CM session acquire failed");
                return AcquireReply::Refused(AcquireRefusal::ClientNotReady);
            }
        };
        if reply["ok"].as_bool() != Some(true) {
            let refusal = reply["refusal"]
                .as_str()
                .map_or(AcquireRefusal::ClientNotReady, AcquireRefusal::from_wire);
            if refusal == AcquireRefusal::LogonRejected {
                self.note_logon_rejected(&reply["logonFailure"], epoch_at_start);
            }
            return AcquireReply::Refused(refusal);
        }
        let (Some(lease_id), Some(steam_id)) = (
            reply["leaseId"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok()),
            reply["steamId"].as_str(),
        ) else {
            return AcquireReply::Refused(AcquireRefusal::ClientNotReady);
        };
        locked(&self.state).held.insert(lease_id);
        // A sign-out or shutdown while the logon was in flight: never keep the lease.
        if self.is_shutting_down() || generation != locked(&self.state).generation {
            self.release(lease_id).await;
            return AcquireReply::Refused(if self.is_shutting_down() {
                AcquireRefusal::ShuttingDown
            } else {
                AcquireRefusal::NotSignedIn
            });
        }

        let licenses = match self.read_licenses(lease_id).await {
            Some(licenses) => licenses,
            None => {
                self.release(lease_id).await;
                return AcquireReply::Refused(AcquireRefusal::ClientNotReady);
            }
        };
        self.report_verdict(Outcome::Healthy, epoch_at_start);
        AcquireReply::Granted(LeaseGrant {
            lease_id,
            steam_id: steam_id.to_string(),
            licenses,
        })
    }

    /// A refused logon: remember what the CM said about it (`getLogonFailure`) and, when the CM refused the
    /// CREDENTIAL itself, send the `expired` verdict under the epoch fence.
    ///
    /// The detail can be missing: the facade asks for it in a second message after the refusal, and a sign-out or
    /// another logon's success in between clears it. A detail that is missing, null or not an object is kept as the
    /// failure `unknown` with no eresult, so a caller told `logon-rejected` can always ask why. It is not judged:
    /// neither case says the credential is bad, and `is_credential_refusal` answers no for `unknown` with no
    /// number (golden `session--logon-rejected-without-detail`, a documented delta, `session/deltas.json`).
    fn note_logon_rejected(&self, detail: &Value, epoch_at_start: u64) {
        let failure = LogonFailure {
            message: detail
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            eresult: detail.get("eresult").and_then(Value::as_i64),
        };
        log::warn!(
            "Steam: the CM rejected the stored-credential logon ({})",
            failure.message
        );
        let credential = failure.is_credential_refusal();
        locked(&self.state).logon_failure = Some(failure);
        if credential {
            self.report_verdict(Outcome::Expired, epoch_at_start);
        }
    }

    /// `buildClient`'s licence read. The outer `None` is a rejected call (the caller drops the lease); the
    /// inner `None` is a list the CM could not read, which stays unknown (C1/WR-05).
    async fn read_licenses(&self, lease_id: u32) -> Option<Option<Value>> {
        match self.cm.licenses(lease_id).await {
            Err(_) => None,
            Ok(reply) => {
                if reply["ok"].as_bool() == Some(true) {
                    Some(reply.get("result").cloned())
                } else {
                    let kind = reply["kind"].as_str().unwrap_or("unknown");
                    log::warn!("Steam CM: the licence list could not be read ({kind})");
                    Some(None)
                }
            }
        }
    }

    /// `reportLogonVerdict` under the epoch fence: sent only when no sign-in or sign-out moved the epoch since the
    /// logon began (P-10, T-49-10).
    fn report_verdict(&self, outcome: Outcome, epoch_at_start: u64) {
        let current = locked(&self.state).epoch;
        if current == epoch_at_start {
            self.sink.changed(SignInChange::Verdict(outcome));
        }
    }

    /// `acquireOpen`: a lease on a session that is ALREADY open, or `None`. Never reads the token and never logs
    /// on: launch-path callers reuse an install's session but can never open one.
    pub async fn acquire_open(&self, reason: &str) -> Option<LeaseGrant> {
        if self.is_shutting_down() {
            return None;
        }
        if !self.admitted("steamcm_session_acquire_open").await {
            return None;
        }
        let reply = self
            .cm
            .session_acquire_open(reason.to_string())
            .await
            .ok()?;
        if reply["ok"].as_bool() != Some(true) {
            return None;
        }
        let lease_id = reply["leaseId"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())?;
        let steam_id = reply["steamId"].as_str()?.to_string();
        locked(&self.state).held.insert(lease_id);
        let Some(licenses) = self.read_licenses(lease_id).await else {
            self.release(lease_id).await;
            return None;
        };
        log::info!("[Steam] CM session reused mode=authenticated reason={reason}");
        Some(LeaseGrant {
            lease_id,
            steam_id,
            licenses,
        })
    }

    /// `ensureConnected`: true when the CM session is open (or was opened). An open session sends a `healthy`
    /// verdict, and the owner clears a stale `credentialsMissing`: the policy deletes nothing itself. Every call
    /// sends its verdict, as `acquire` does on every grant; a verdict that changes nothing is the owner's to drop
    /// (it records and publishes nothing for it). A closed session is opened through the policy path, which sends
    /// its own verdict, so one call never sends two, and the lease is let go at once. Nothing in production calls
    /// this method today; only tests do.
    pub async fn ensure_connected(&self) -> bool {
        if self.is_shutting_down() {
            return false;
        }
        // Captured before the configure gate and the first CM call: a sign-in or a sign-out that lands while
        // either is in flight makes this verdict stale.
        let epoch_at_start = locked(&self.state).epoch;
        if !self.admitted("steamcm_session_status").await {
            return false;
        }
        match self.cm.session_status().await {
            Ok(status) if status["connected"].as_bool() == Some(true) => {
                match self.cm.session_ensure_connected().await {
                    Ok(reply) if reply["connected"].as_bool() == Some(true) => {
                        self.report_verdict(Outcome::Healthy, epoch_at_start);
                        return true;
                    }
                    Ok(_) => {}
                    Err(_) => log::warn!("Steam: the Rust CM session check failed"),
                }
            }
            Ok(_) => {}
            Err(_) => log::warn!("Steam: the Rust CM session check failed"),
        }
        // Not connected: open the session through the policy path, then let the lease go.
        match self.acquire("user-refresh").await {
            AcquireReply::Granted(grant) => {
                self.release(grant.lease_id).await;
                true
            }
            AcquireReply::Refused(_) => false,
        }
    }

    /// `SteamUser.sessionGeneration++` plus the rest of what a sign-out fences: bumps the generation (a logon
    /// already in flight, or still reading its token, keeps no lease and never logs on, T-90-21, WR-01), moves the sign-in epoch (a verdict from before the sign-out
    /// is stale, P-10), marks the account signed out until the next sign-in (a stored-token acquire that starts
    /// during the sign-out is refused, whatever `isLoggedIn` still says) and forgets the last logon failure. Sign-out (90-11) calls it FIRST, before any await.
    /// Leases already handed out stay releasable: the TS `logout` dropped its table, not the Rust session's
    /// leases, and a later release still reached the CM.
    pub fn sign_out_fence(&self) {
        let mut st = locked(&self.state);
        st.generation += 1;
        st.epoch += 1;
        st.signed_out = true;
        st.logon_failure = None;
    }

    /// `noteSignInSucceeded`'s epoch bump: a verdict from a logon that began before the sign-in is stale
    /// (T-49-10), and it ends the signed-out marker. Sign-in (90-11) calls it on success.
    pub fn note_signed_in(&self) {
        let mut st = locked(&self.state);
        st.epoch += 1;
        st.signed_out = false;
    }

    /// `getPersistedSteamId64`: `userData.steamId` when it is a string of decimal digits (a SteamID64), else
    /// `None`. A number, an empty string and a name are all `None`.
    pub fn persisted_steam_id64(&self) -> Option<String> {
        let user_data = self.config.get("userData")?;
        let steam_id = user_data.get("steamId")?.as_str()?;
        (!steam_id.is_empty() && steam_id.bytes().all(|b| b.is_ascii_digit()))
            .then(|| steam_id.to_string())
    }

    /// `release(leaseId)`, idempotent: a lease this policy does not hold (never handed out, or already released)
    /// makes no CM call and answers `false`. A failed release is a warning, never an error: the lease is gone
    /// from this side either way. Awaited by the caller; nothing is spawned.
    pub async fn release(&self, lease_id: u32) -> bool {
        if !locked(&self.state).held.remove(&lease_id) {
            return false;
        }
        if self.cm.session_release(lease_id).await.is_err() {
            log::warn!("Steam: the Rust CM lease release failed");
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_numeric_eresult_decides_alone_and_a_name_only_without_one() {
        for n in CREDENTIAL_REFUSAL_ERESULTS {
            assert!(is_credential_refusal("Anything", Some(n)));
        }
        for n in [1, 34, 84] {
            assert!(!is_credential_refusal("AccessDenied", Some(n)));
        }
        for name in CREDENTIAL_REFUSAL_NAMES {
            assert!(is_credential_refusal(name, None));
        }
        assert!(!is_credential_refusal("RateLimitExceeded", None));
    }

    #[test]
    fn an_acquire_reply_never_prints_a_token() {
        let granted = AcquireReply::Granted(LeaseGrant {
            lease_id: 7,
            steam_id: "76561190000000001".to_string(),
            licenses: Some(json!([{ "package_id": 10 }])),
        });
        let refused = AcquireReply::Refused(AcquireRefusal::LogonRejected);
        for reply in [&granted, &refused] {
            let text = format!("{reply:?} {}", reply.to_wire());
            assert!(!text.to_ascii_lowercase().contains("token"), "{text}");
        }
        assert_eq!(
            granted.to_wire(),
            json!({ "ok": true, "leaseId": 7, "steamId": "76561190000000001", "licenses": [{ "package_id": 10 }] })
        );
        assert_eq!(
            refused.to_wire(),
            json!({ "ok": false, "refusal": "logon-rejected" })
        );
    }

    #[test]
    fn an_unread_licence_list_serialises_as_null_not_empty() {
        let grant = AcquireReply::Granted(LeaseGrant {
            lease_id: 1,
            steam_id: "1".to_string(),
            licenses: None,
        });
        assert_eq!(grant.to_wire()["licenses"], Value::Null);
    }

    #[test]
    fn an_unknown_refusal_word_is_client_not_ready() {
        assert_eq!(
            AcquireRefusal::from_wire("something-new"),
            AcquireRefusal::ClientNotReady
        );
        assert_eq!(
            AcquireRefusal::from_wire("token-absent"),
            AcquireRefusal::TokenAbsent
        );
    }
}
