//! Sign-in (QR, credentials, SteamGuard) and sign-out, over [`crate::ports::CmPort`], the token source and
//! [`crate::ports::SignInSink`] (Phase 90, STM-02, D-10): a port of `userSignIn.ts`, `userSignInState.ts` and
//! `SteamUser.logout`, replayed against `tests/fixtures/golden/{signin_qr,signin_credentials,signout}`.
//!
//! The flows themselves are the CM client's (a Web API sign-in flow id the CM answers status for). What lives
//! here is the state machine around them: the one live flow slot, the QR and credential session states the
//! renderer polls, the finalise that turns a `done` flow into a signed-in account, and the sign-out. The renderer
//! payloads ([`QrReply`], [`CredentialReply`], [`GuardReply`]) are the TypeScript's, unchanged (D-15), with one
//! optional field added to the two poll replies: `approved` (quick 261203-chx, see the fence below).
//!
//! The finalise (Pitfall 4) is where a port loses behaviour silently, so each fence is a replayed golden case:
//!
//! - the refresh token is written BEFORE the persona logon (79 D-06), so a failed logon never loses it, and a
//!   token the store did not confirm is not a sign-in: a refused write commits nothing (no `isLoggedIn`, no
//!   `SignedIn`, no epoch bump, no CM logon, no `userData`), the state settles on `error` and the user is told once
//!   through [`SignInSink::token_notice`] (quick 261203-a4l; a documented delta from the recorded TypeScript, which
//!   swallowed the failed write and signed in with no token stored: `signin_qr/deltas.json`);
//! - it is memoised on the slot, so overlapping polls finalise once;
//! - it captures the sign-out count and the slot identity: a superseded or signed-out finalise clears the token
//!   it stored (only a write the store confirmed: a refused write stored nothing, and the slot may hold an earlier
//!   account's token or a newer attempt's), writes no `isLoggedIn` before the commit and no `userData` after a
//!   sign-out. A refused delete (the
//!   sign-out's, or the superseded finalise's after a sign-out) never undoes the sign-out: the answer of
//!   [`CachedToken::clear`] is acted on, and the user is told once, through [`SignInSink::token_notice`], that the
//!   saved sign-in is still on this computer (quick 261203-a4l);
//! - the sign-in is committed by `isLoggedIn`, `credentialsMissing` deleted, the epoch bump
//!   ([`SessionPolicy::note_signed_in`], P-10) and one [`SignInChange::SignedIn`];
//! - a QR or credential poll whose flow stopped being the live one during its status read (a newer start, a
//!   sign-out) is dropped and answers from the state, so a late answer for an attempt that is over cannot mark
//!   the newer attempt done or errored (quick 261203-7fx for QR, 261203-a4k for credentials; a documented delta
//!   from the recorded TypeScript). The same holds for every write that follows a settle wait or a finalise
//!   ([`SignIn::record_if_live`]), and a new attempt resets its state and drops the old flow's slot in ONE hold of
//!   the state lock ([`SignIn::begin_attempt`]), because between the two the old flow is still the live one;
//! - a failed start (QR or credentials, in every shape that answers `error`) leaves its state at `error`, unless
//!   a newer start or a sign-out has taken over ([`SignIn::fail_attempt`]), so a poll after it answers `error`
//!   and the next start begins from `waiting` (quick 261203-a4k; a documented delta from the recorded
//!   TypeScript, which left the state at `waiting`). A failed start whose reply names a flow (a credential start
//!   with a status that is not usable, a QR start with a flow id and no challenge) also cancels that flow, by its
//!   id, so it does not keep polling Steam until its own deadline (quick 261203-chx);
//! - a start that succeeds after a newer start (of either kind) or a sign-out has moved the attempt number installs
//!   no slot, cancels the flow its reply named, by id, and answers `error` ([`SignIn::install_if_newest`], quick
//!   261203-nwv), so an attempt that is over cannot take the flow slot of the attempt the user is in. For two starts
//!   of one kind this needs the CM too: it replaces only the flows that were live when a start began
//!   (`gamelib-steamcm` `Flows::replace_live`), so the newer attempt's flow is still there;
//! - a sign-out resets BOTH session states to `waiting` (quick 261203-chx; the recorded TypeScript reset the
//!   credential state to `error`, so a credential poll before any start answered `error` for a flow nobody
//!   started);
//! - the token write is bounded at [`TOKEN_WRITE_BOUND_MS`] (quick 261203-chx), so a store that never answers cannot
//!   keep the window on `waiting` for ever: past the bound the sign-in ends as a refused write does (the same error
//!   line, one [`TokenNotice::NotSaved`], the poll or the guard submit told it failed). The write is never dropped,
//!   because the OS call behind it cannot be cancelled: it goes on in the background, and when it lands confirmed
//!   its token is deleted again. A persona with an empty name is no name, so a `done` never carries an empty
//!   username;
//! - a poll answers `done` only once the sign-in is committed and its finalise has settled, and always with the
//!   username (quick 261203-chx; a documented delta from the recorded TypeScript, which answered `done` with no
//!   username as soon as the flow was done, so a finalise that failed was heard as `done` and then `error`).
//!   Until then it answers `waiting` with `approved: true`, and the session state stays `waiting`: only
//!   [`SignIn::record_if_live`], after the finalise, moves it to `done` (with the username) or `error`. The window
//!   needs the approval to be told: it stops its 110 s QR refresh (a newer start would supersede the sign-in that is
//!   finishing) and shows that the sign-in is being completed.
//!
//! Background work (D-19): a poll that reads `done` answers at once (`waiting` with `approved`) and finalises in
//! the background, as the TS did (the window polls on a 2 s interval that does not wait for the previous call). The
//! background finalise and the
//! fire-and-forget flow cancels run through `spawn_detached`: the call is issued in the caller's turn, the rest
//! continues on the runtime holding a `gamelib_core::shutdown::global()` registrant for exactly as long as it is
//! in flight, and it stops on the shutdown token. The 1 s settle wait holds one for its loop and stops on the
//! token. No task outlives the sign-in it belongs to.
//!
//! Secret hygiene (T-28-04, T-90-31): the password, a guard code and the refresh token are in no `Debug` output
//! ([`CredentialArgs`], [`GuardArgs`] and `DoneInfo` redact them) and no log line; a log line names the flow
//! state, a fixed reason and a count only.

use std::sync::{Arc, Mutex, MutexGuard};
use std::task::Context;
use std::time::Duration;

use futures_util::future::{BoxFuture, FutureExt, Shared};
use gamelib_core::shutdown;
use gamelib_store::json::{Json, Obj};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ports::{CmPort, ConfigPort, SignInChange, SignInSink, TokenFailure, TokenNotice};
use crate::session::{AcquireReply, SessionPolicy};
use crate::token::{failure_word, CachedToken};
use crate::trigger::AuthTriggerState;

/// Poll cadence while a flow is waited on; the flow's own deadline (120 s / 180 s) ends it.
pub const RUST_WAIT_INTERVAL_MS: u64 = 1000;
/// Safety cap on wait iterations, above the longest flow deadline (180 s).
pub const RUST_WAIT_MAX_ITERATIONS: u32 = 200;
/// A rejected status read is not a failed sign-in: it reads as `waiting` until this many fail in a row.
pub const STATUS_READ_FAILURE_LIMIT: u32 = 3;
/// EResults that mean "that code was wrong" and leave the flow waiting for another one (65 email, 88
/// authenticator).
pub const WRONG_GUARD_CODE_ERESULTS: [i64; 2] = [65, 88];
/// The persona read of the sign-in is bounded at this.
pub const SIGN_IN_PERSONA_TIMEOUT_MS: u64 = 5000;
/// How long the finalise waits for the token store to answer the refresh-token write, in milliseconds. A write can
/// wait on a person at a Keychain or keyring prompt, and the slowest Keychain call this repo has measured took
/// 291 s (`keyring_dispatch.rs`), so the bound is 300 s: past it the store is not going to answer. Everything after
/// the write has a bound of its own (configure 10 s, logon 35 s, persona 5 s), so the whole finalise is bounded.
/// Without one, a store that never answers leaves the window on "Completing sign-in..." for ever (quick
/// 261203-chx). A write that lands after the bound is deleted again: see `run_finalize`.
pub const TOKEN_WRITE_BOUND_MS: u64 = 300_000;
/// The username when neither the flow nor the persona read named one.
pub const FALLBACK_USERNAME: &str = "Steam User";

const REGISTRANT_FINALISE: &str = "steam-signin-finalise";
const REGISTRANT_CANCEL: &str = "steam-signin-cancel";
const REGISTRANT_ANON_CLOSE: &str = "steam-signin-anon-close";
const REGISTRANT_WAIT: &str = "steam-signin-wait";
const REGISTRANT_SIGN_OUT: &str = "steam-signout";

// ---------------------------------------------------------------------------------------------
// Renderer payloads
// ---------------------------------------------------------------------------------------------

/// The `status` word of a renderer reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyStatus {
    Done,
    Waiting,
    Error,
    GuardRequired,
}

impl ReplyStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ReplyStatus::Done => "done",
            ReplyStatus::Waiting => "waiting",
            ReplyStatus::Error => "error",
            ReplyStatus::GuardRequired => "guard_required",
        }
    }
}

impl From<SessionStatus> for ReplyStatus {
    fn from(status: SessionStatus) -> ReplyStatus {
        match status {
            SessionStatus::Waiting => ReplyStatus::Waiting,
            SessionStatus::Done => ReplyStatus::Done,
            SessionStatus::Error => ReplyStatus::Error,
        }
    }
}

/// What `startQRLogin` and `pollQRLogin` answer: `{ status, username?, challengeUrl?, approved? }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrReply {
    pub status: ReplyStatus,
    pub username: Option<String>,
    pub challenge_url: Option<String>,
    /// Steam has accepted the sign-in and GameLib is finishing it; only ever set with `waiting`. The window keeps
    /// polling: `done` follows with the username, or `error` (quick 261203-chx).
    pub approved: bool,
}

impl QrReply {
    fn bare(status: ReplyStatus) -> QrReply {
        QrReply {
            status,
            username: None,
            challenge_url: None,
            approved: false,
        }
    }

    /// The wire object; an absent field is omitted, as `undefined` is in the TypeScript's JSON. `approved` is
    /// written only when it is set, so every other reply keeps its bytes.
    pub fn to_wire(&self) -> Value {
        let mut out = json!({ "status": self.status.as_str() });
        if let Some(username) = &self.username {
            out["username"] = json!(username);
        }
        if let Some(url) = &self.challenge_url {
            out["challengeUrl"] = json!(url);
        }
        if self.approved {
            out["approved"] = json!(true);
        }
        out
    }
}

impl Serialize for QrReply {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_wire().serialize(serializer)
    }
}

/// The kind of code a SteamGuard prompt asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardCodeType {
    Email,
    Device,
}

impl GuardCodeType {
    pub fn as_str(self) -> &'static str {
        match self {
            GuardCodeType::Email => "email",
            GuardCodeType::Device => "device",
        }
    }
}

/// What `startCredentialLogin` and `pollCredentialLogin` answer: `{ status, username?, canApprove?, codeType?,
/// approved? }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialReply {
    pub status: ReplyStatus,
    pub username: Option<String>,
    pub can_approve: Option<bool>,
    pub code_type: Option<GuardCodeType>,
    /// Steam has accepted the sign-in and GameLib is finishing it; only ever set with `waiting`. The window keeps
    /// polling: `done` follows with the username, or `error` (quick 261203-chx).
    pub approved: bool,
}

impl CredentialReply {
    fn bare(status: ReplyStatus) -> CredentialReply {
        CredentialReply {
            status,
            username: None,
            can_approve: None,
            code_type: None,
            approved: false,
        }
    }

    pub fn to_wire(&self) -> Value {
        let mut out = json!({ "status": self.status.as_str() });
        if let Some(username) = &self.username {
            out["username"] = json!(username);
        }
        if let Some(can_approve) = self.can_approve {
            out["canApprove"] = json!(can_approve);
        }
        if let Some(code_type) = self.code_type {
            out["codeType"] = json!(code_type.as_str());
        }
        if self.approved {
            out["approved"] = json!(true);
        }
        out
    }
}

impl Serialize for CredentialReply {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_wire().serialize(serializer)
    }
}

/// Why a guard submit failed, so the window can tell a retry from a restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardFailure {
    /// Steam rejected the code (EResult 65 email, 88 authenticator); another may be submitted.
    WrongCode,
    /// The submit itself did not complete; the flow was not changed, so another submit may work.
    Failed,
    /// There is no live flow to submit to any more; the sign-in has to start again.
    Expired,
}

impl GuardFailure {
    pub fn as_str(self) -> &'static str {
        match self {
            GuardFailure::WrongCode => "wrongCode",
            GuardFailure::Failed => "failed",
            GuardFailure::Expired => "expired",
        }
    }
}

/// What `submitSteamGuardCode` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardReply {
    Done { username: Option<String> },
    Error { reason: GuardFailure },
}

impl GuardReply {
    pub fn to_wire(&self) -> Value {
        match self {
            GuardReply::Done { username } => {
                let mut out = json!({ "status": "done" });
                if let Some(username) = username {
                    out["username"] = json!(username);
                }
                out
            }
            GuardReply::Error { reason } => json!({ "status": "error", "reason": reason.as_str() }),
        }
    }
}

impl Serialize for GuardReply {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_wire().serialize(serializer)
    }
}

/// The renderer's credential sign-in arguments. The password is a secret: `Debug` never prints it.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialArgs {
    pub account_name: String,
    pub password: String,
}

impl std::fmt::Debug for CredentialArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CredentialArgs { account_name: .., password: .. }")
    }
}

/// The renderer's guard-code argument. The code is a secret: `Debug` never prints it.
#[derive(Clone, Deserialize)]
pub struct GuardArgs {
    pub code: String,
}

impl std::fmt::Debug for GuardArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GuardArgs { code: .. }")
    }
}

// ---------------------------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------------------------

/// The status of a QR or credential session as the renderer polls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Waiting,
    Done,
    Error,
}

impl SessionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            SessionStatus::Waiting => "waiting",
            SessionStatus::Done => "done",
            SessionStatus::Error => "error",
        }
    }
}

/// A QR or credential session state: a status and, once the finalise settled, the username. `done` is written only
/// together with the username and only after the finalise (quick 261203-chx): while the finalise runs the state
/// is still `waiting`, and a poll says `waiting` with `approved`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionState {
    pub status: SessionStatus,
    pub username: Option<String>,
}

impl SessionState {
    pub fn new(status: SessionStatus) -> SessionState {
        SessionState {
            status,
            username: None,
        }
    }

    pub fn done(username: impl Into<String>) -> SessionState {
        SessionState {
            status: SessionStatus::Done,
            username: Some(username.into()),
        }
    }

    /// `{ status, username? }`, the shape the goldens record.
    pub fn to_wire(&self) -> Value {
        let mut out = json!({ "status": self.status.as_str() });
        if let Some(username) = &self.username {
            out["username"] = json!(username);
        }
        out
    }
}

/// Why a finalise gave no username.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinalizeError {
    /// A sign-out or a newer attempt landed while this one was finalising.
    Superseded,
    /// A poll read `finalizing` with no finalise behind it.
    Missing,
    /// The store did not confirm the token, so nothing was committed (quick 261203-a4l).
    TokenNotSaved,
}

impl FinalizeError {
    /// The TS error's `name`, for the log line.
    fn name(self) -> &'static str {
        match self {
            FinalizeError::Superseded => "SignInSupersededError",
            FinalizeError::Missing => "Error",
            FinalizeError::TokenNotSaved => "TokenNotSavedError",
        }
    }
}

type Finalize = Shared<BoxFuture<'static, Result<String, FinalizeError>>>;

struct SlotInner {
    last_challenge_url: Option<String>,
    /// Consecutive failed status reads; one success resets it.
    read_failures: u32,
    /// The memoised finalise: set once, by the first poll that read `done`.
    finalize: Option<Finalize>,
}

/// The live flow. Identity is the `Arc` (the TS compares the slot object), so a poll that held a slot across
/// an await can tell whether it is still the live one.
struct Slot {
    flow_id: String,
    inner: Mutex<SlotInner>,
}

impl Slot {
    fn new(flow_id: String, last_challenge_url: Option<String>) -> Arc<Slot> {
        Arc::new(Slot {
            flow_id,
            inner: Mutex::new(SlotInner {
                last_challenge_url,
                read_failures: 0,
                finalize: None,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, SlotInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

struct State {
    session: Option<Arc<Slot>>,
    qr: SessionState,
    /// The last status `poll_qr` LOGGED, so the poll loop logs only a change. It records the flow's own word, as
    /// the recordings do: a poll that answered `waiting` with `approved` logs `done` (the flow is done), and the
    /// finalise's own log line says how it ended (quick 261203-chx).
    qr_last_logged: Option<SessionStatus>,
    cred: SessionState,
    sign_out_count: u64,
    /// The number of the newest sign-in attempt; every start and every sign-out moves it, so a start that is
    /// answered late can tell whether it is still the newest. Read by [`SignIn::fail_attempt`] (a failed start) and
    /// [`SignIn::install_if_newest`] (a start that succeeded). It is not part of [`SignInView`].
    attempt: u64,
}

impl State {
    fn initial() -> State {
        State {
            session: None,
            qr: SessionState::new(SessionStatus::Waiting),
            qr_last_logged: None,
            cred: SessionState::new(SessionStatus::Waiting),
            sign_out_count: 0,
            attempt: 0,
        }
    }

    /// Whether `slot` is the live flow, by `Arc` identity: the one definition of "still the live flow".
    fn is_live(&self, slot: &Arc<Slot>) -> bool {
        self.session
            .as_ref()
            .is_some_and(|live| Arc::ptr_eq(live, slot))
    }
}

/// The live flow as a view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotView {
    pub flow_id: String,
    pub last_challenge_url: Option<String>,
    pub read_failures: u32,
    pub finalising: bool,
}

/// The sign-in state after a step: what the goldens record as `result.state`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInView {
    pub session: Option<SlotView>,
    pub qr: SessionState,
    pub qr_last_logged: Option<SessionStatus>,
    pub cred: SessionState,
    pub sign_out_count: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Qr,
    Cred,
}

// ---------------------------------------------------------------------------------------------
// The flow status the CM answers
// ---------------------------------------------------------------------------------------------

/// A `done` flow's result. The refresh token is a secret: `Debug` never prints it.
#[derive(Clone)]
struct DoneInfo {
    refresh_token: String,
    account_name: Option<String>,
    steam_id: Option<String>,
}

impl std::fmt::Debug for DoneInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DoneInfo { .. }")
    }
}

#[derive(Debug, Clone)]
enum FlowStatus {
    Waiting {
        challenge_url: Option<String>,
    },
    Done(DoneInfo),
    Error {
        reason: Option<String>,
        eresult: Option<i64>,
    },
    /// `guardRequired`, or a word this port does not know: both read as waiting, as in the TS.
    Other,
}

fn non_empty(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

impl FlowStatus {
    fn parse(reply: &Value) -> FlowStatus {
        match reply["status"].as_str() {
            Some("waiting") => FlowStatus::Waiting {
                challenge_url: non_empty(&reply["challengeUrl"]),
            },
            Some("done") => match non_empty(&reply["refreshToken"]) {
                Some(refresh_token) => FlowStatus::Done(DoneInfo {
                    refresh_token,
                    account_name: non_empty(&reply["accountName"]),
                    steam_id: non_empty(&reply["steamId"]),
                }),
                // A done flow with no token cannot be finalised.
                None => FlowStatus::Error {
                    reason: Some("malformedDone".to_string()),
                    eresult: None,
                },
            },
            Some("error") => FlowStatus::Error {
                reason: reply["reason"].as_str().map(str::to_string),
                eresult: reply["eresult"].as_i64(),
            },
            _ => FlowStatus::Other,
        }
    }
}

/// What a status read came to: the status, or "another poll is already finalising".
enum FlowRead {
    Status(FlowStatus),
    /// Another poll already read `done` and is finalising: the flow is dropped on the CM side by now, so an
    /// overlapping poll would read `unknownFlow` and fail a sign-in that just succeeded.
    Finalizing,
}

fn log_flow_error(what: &str, reason: Option<&str>, eresult: Option<i64>) {
    log::error!(
        "{what}: {} EResult={}",
        reason.unwrap_or("error"),
        eresult.map_or_else(|| "unknown".to_string(), |n| n.to_string())
    );
}

// ---------------------------------------------------------------------------------------------
// Detached work
// ---------------------------------------------------------------------------------------------

/// Runs `work` as a fire-and-forget task that holds a shutdown registrant while in flight and stops on the
/// shutdown token. It is polled once in the caller's turn, so the call it makes first (a CM channel) is issued
/// when the TypeScript issued it, and only what is left after its first suspension runs on the runtime.
/// Without a runtime nothing is started (the work is dropped with a warning).
fn spawn_detached(name: &'static str, work: BoxFuture<'static, ()>) {
    if tokio::runtime::Handle::try_current().is_err() {
        log::warn!("Steam sign-in: no runtime for background work ({name})");
        return;
    }
    let registrant = shutdown::global().register(name);
    let token = shutdown::global().token();
    let mut task: BoxFuture<'static, ()> = Box::pin(async move {
        let _registrant = registrant;
        tokio::select! {
            () = token.cancelled() => {}
            () = work => {}
        }
    });
    let waker = futures_util::task::noop_waker();
    let mut cx = Context::from_waker(&waker);
    // A task that suspends is polled again by the runtime with its own waker straight away.
    if task.as_mut().poll(&mut cx).is_pending() {
        tokio::spawn(task);
    }
}

// ---------------------------------------------------------------------------------------------
// SignIn
// ---------------------------------------------------------------------------------------------

/// The sign-in state machine of one boot. Share one instance (an `Arc`) between the QR, credential, guard and
/// sign-out channels.
pub struct SignIn {
    policy: Arc<SessionPolicy>,
    token: Arc<CachedToken>,
    trigger: Arc<AuthTriggerState>,
    config: Arc<dyn ConfigPort>,
    sink: Arc<dyn SignInSink>,
    cm: Arc<dyn CmPort>,
    state: Mutex<State>,
}

impl SignIn {
    pub fn new(
        policy: Arc<SessionPolicy>,
        token: Arc<CachedToken>,
        trigger: Arc<AuthTriggerState>,
        config: Arc<dyn ConfigPort>,
        sink: Arc<dyn SignInSink>,
        cm: Arc<dyn CmPort>,
    ) -> Arc<SignIn> {
        Arc::new(SignIn {
            policy,
            token,
            trigger,
            config,
            sink,
            cm,
            state: Mutex::new(State::initial()),
        })
    }

    fn st(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn is_current(&self, slot: &Arc<Slot>) -> bool {
        self.st().is_live(slot)
    }

    fn sign_out_count(&self) -> u64 {
        self.st().sign_out_count
    }

    /// Sets the family's state to `error` for a start that failed, only while `attempt` (the number
    /// [`SignIn::begin_attempt`] gave it) is still the newest: a newer start or a sign-out has moved the number
    /// and owns the state now. It is a number and not the slot check of [`SignIn::record_if_live`] because a
    /// start has no slot yet, and the newer start may have none yet either. One hold of the state lock.
    fn fail_attempt(&self, attempt: u64, family: Family) {
        let mut st = self.st();
        if st.attempt != attempt {
            return;
        }
        let failed = SessionState::new(SessionStatus::Error);
        match family {
            Family::Qr => st.qr = failed,
            Family::Cred => st.cred = failed,
        }
    }

    /// Installs `slot` as the live flow only while `attempt` (the number [`SignIn::begin_attempt`] gave the start)
    /// is still the newest, and answers whether it did. A newer start (of either kind) or a sign-out has moved the
    /// number and owns the slot and the states now, so a start answered after it writes nothing: its caller cancels
    /// the flow it brought, by id (quick 261203-nwv). It is a number and not the slot check of
    /// [`SignIn::record_if_live`] because a start has no slot to compare, and the newer start may have none yet
    /// either (it can itself still be in flight). The check and the write are ONE hold of the state lock, so a start
    /// on another thread cannot land between them. It takes the lock itself: never call it while holding the state
    /// guard (the lock is not reentrant).
    fn install_if_newest(&self, attempt: u64, slot: Arc<Slot>) -> bool {
        let mut st = self.st();
        if st.attempt != attempt {
            return false;
        }
        st.session = Some(slot);
        true
    }

    /// Writes `next` into the family's state only while `slot` is still the live flow, and answers whether it
    /// did. The check and the write are ONE hold of the state lock, so a start on another thread cannot land
    /// between them: never call this while holding the state guard (the lock is not reentrant).
    fn record_if_live(&self, slot: &Arc<Slot>, family: Family, next: SessionState) -> bool {
        let mut st = self.st();
        if !st.is_live(slot) {
            return false;
        }
        match family {
            Family::Qr => st.qr = next,
            Family::Cred => st.cred = next,
        }
        true
    }

    fn config_set(&self, key: &str, value: Json) {
        if self.config.set(key, value).is_err() {
            log::warn!("Steam sign-in: {key} could not be stored");
        }
    }

    fn config_delete(&self, key: &str) {
        if self.config.delete(key).is_err() {
            log::warn!("Steam sign-in: {key} could not be cleared");
        }
    }

    /// The state the goldens record after a step.
    pub fn view(&self) -> SignInView {
        let st = self.st();
        SignInView {
            session: st.session.as_ref().map(|slot| {
                let inner = slot.lock();
                SlotView {
                    flow_id: slot.flow_id.clone(),
                    last_challenge_url: inner.last_challenge_url.clone(),
                    read_failures: inner.read_failures,
                    finalising: inner.finalize.is_some(),
                }
            }),
            qr: st.qr.clone(),
            qr_last_logged: st.qr_last_logged,
            cred: st.cred.clone(),
            sign_out_count: st.sign_out_count,
        }
    }

    /// Puts every field a sign-out resets into a chosen state, with a live flow slot named `flow_id`. A test
    /// seam (the sign-out goldens start from a dirtied state); nothing in production calls it.
    #[doc(hidden)]
    pub fn seed_state(
        &self,
        flow_id: &str,
        qr: SessionState,
        qr_last_logged: Option<SessionStatus>,
        cred: SessionState,
    ) {
        let mut st = self.st();
        st.session = Some(Slot::new(flow_id.to_string(), None));
        st.qr = qr;
        st.qr_last_logged = qr_last_logged;
        st.cred = cred;
    }

    /// Fire and forget: the cancel is issued now and its answer is never read.
    fn cancel_flow(&self, flow_id: String) {
        let cm = Arc::clone(&self.cm);
        spawn_detached(
            REGISTRANT_CANCEL,
            Box::pin(async move {
                let _ = cm.signin_cancel(flow_id).await;
            }),
        );
    }

    /// `dropPreviousForRust`, with the reset of the family's state: a new attempt begins. The old slot is taken
    /// out and the state reset to `waiting` (for QR also the last-logged status) in ONE hold of the state lock.
    /// Between a reset and a drop the old flow would still be the live one, so a late answer of it could pass
    /// [`SignIn::record_if_live`] and land on the state that was just reset. The old flow is cancelled after the
    /// lock is released. Moves the attempt number and answers the new one.
    fn begin_attempt(&self, family: Family) -> u64 {
        let (previous, attempt) = {
            let mut st = self.st();
            st.attempt += 1;
            let previous = st.session.take();
            match family {
                Family::Qr => {
                    st.qr = SessionState::new(SessionStatus::Waiting);
                    st.qr_last_logged = None;
                }
                Family::Cred => st.cred = SessionState::new(SessionStatus::Waiting),
            }
            (previous, st.attempt)
        };
        if let Some(slot) = previous {
            self.cancel_flow(slot.flow_id.clone());
        }
        attempt
    }

    /// `readFlowStatus`.
    async fn read_flow_status(&self, slot: &Arc<Slot>) -> FlowRead {
        if slot.lock().finalize.is_some() {
            return FlowRead::Finalizing;
        }
        match self.cm.signin_status(slot.flow_id.clone()).await {
            Ok(reply) => {
                let status = FlowStatus::parse(&reply);
                let mut inner = slot.lock();
                inner.read_failures = 0;
                if !matches!(status, FlowStatus::Done(_)) && inner.finalize.is_some() {
                    return FlowRead::Finalizing;
                }
                FlowRead::Status(status)
            }
            Err(_) => {
                let failures = {
                    let mut inner = slot.lock();
                    if inner.finalize.is_some() {
                        return FlowRead::Finalizing;
                    }
                    inner.read_failures += 1;
                    inner.read_failures
                };
                log::warn!(
                    "Steam sign-in status read failed {failures}/{STATUS_READ_FAILURE_LIMIT}"
                );
                if failures < STATUS_READ_FAILURE_LIMIT {
                    return FlowRead::Status(FlowStatus::Waiting {
                        challenge_url: None,
                    });
                }
                // Giving up: cancel the flow so an approval that lands now is not left holding a token.
                self.cancel_flow(slot.flow_id.clone());
                FlowRead::Status(FlowStatus::Error {
                    reason: Some("statusReadFailed".to_string()),
                    eresult: None,
                })
            }
        }
    }

    // -- the finalise ---------------------------------------------------------------------------

    /// `finalizeRustSignIn`: the memoised done-handling. The memo is stored on the slot at once; the work runs
    /// when a caller (the background owner, a settle wait) polls it.
    /// Also answers whether there was no finalise on the slot before this call, read in the same hold of the slot
    /// lock that stores the memo: the first caller starts the background work, and nothing else keeps two polls
    /// from both starting it now that a poll no longer flips the state (quick 261203-chx).
    fn finalize(self: &Arc<Self>, slot: &Arc<Slot>, done: Option<DoneInfo>) -> (Finalize, bool) {
        let sign_outs = self.sign_out_count();
        let mut inner = slot.lock();
        if let Some(memo) = &inner.finalize {
            return (memo.clone(), false);
        }
        let Some(done) = done else {
            let missing = futures_util::future::ready(Err(FinalizeError::Missing))
                .boxed()
                .shared();
            return (missing, true);
        };
        let this = Arc::clone(self);
        let live = Arc::clone(slot);
        let memo = async move { this.run_finalize(live, done, sign_outs).await }
            .boxed()
            .shared();
        inner.finalize = Some(memo.clone());
        (memo, true)
    }

    async fn run_finalize(
        self: Arc<Self>,
        slot: Arc<Slot>,
        done: DoneInfo,
        sign_outs: u64,
    ) -> Result<String, FinalizeError> {
        if !self.is_current(&slot) {
            return Err(FinalizeError::Superseded);
        }
        // The write is held as an owned future and awaited by reference, so that a store that does not answer
        // within the bound can be given up on without dropping the write: the OS call behind it cannot be
        // cancelled and may still store the token.
        let token = Arc::clone(&self.token);
        let secret = done.refresh_token.clone();
        let mut write: BoxFuture<'static, Result<(), TokenFailure>> =
            Box::pin(async move { token.write(&secret).await });
        let stored =
            match tokio::time::timeout(Duration::from_millis(TOKEN_WRITE_BOUND_MS), &mut write)
                .await
            {
                Ok(answer) => answer,
                Err(_) => {
                    // From here the outcome is as for a refused write (the error line, the notice and the answer
                    // below). The write itself goes on in the background: when it lands confirmed, its token is
                    // deleted again. Leaving it would put this account's token in the store while the config
                    // document names whatever account is signed in, or none. If a newer attempt has signed in
                    // meanwhile, this delete takes that attempt's token too. That is the safe side: the late write
                    // may have replaced it, and an account without a token is asked to sign in again, while an
                    // account with another account's token would log on as the wrong one.
                    let this = Arc::clone(&self);
                    spawn_detached(
                        REGISTRANT_FINALISE,
                        Box::pin(async move {
                            if write.await.is_ok() {
                                this.take_back_token(sign_outs).await;
                            }
                        }),
                    );
                    Err(TokenFailure::Timeout)
                }
            };
        if !self.is_current(&slot) {
            // The sign-out's own clear may have run before this write landed. Only a write the store confirmed
            // is taken back: a refused one stored nothing, and the slot may hold an earlier account's token or a
            // newer attempt's, which a delete here would remove.
            if stored.is_ok() {
                self.take_back_token(sign_outs).await;
            }
            return Err(FinalizeError::Superseded);
        }
        if let Err(reason) = stored {
            // A token the store did not confirm is not a sign-in: the first Refresh reads the token from the same
            // store, so a sign-in without one never worked past its own window. Nothing below runs, so nothing
            // has to be taken back, and an account that was signed in before keeps its document and its token.
            // A shutdown that has begun refuses the write too, so an exit during a sign-in no longer leaves a
            // signed-in account with no token for the next boot.
            log::error!(
                "Steam sign-in: the token could not be stored, so the sign-in was not completed ({})",
                failure_word(reason)
            );
            self.sink.token_notice(TokenNotice::NotSaved);
            return Err(FinalizeError::TokenNotSaved);
        }
        // The commit, in one hold of the state lock that re-checks the slot: a sign-out deletes these keys straight
        // after it takes the slot under this lock, so a commit on another thread either ran before it (and is
        // deleted) or finds the slot gone. A check without the lock would let the deletes land first and be
        // overwritten (90 WR-05).
        let committed = {
            let st = self.st();
            let live = st.is_live(&slot);
            if live {
                self.config_set("isLoggedIn", Json::Bool(true));
                self.config_delete("credentialsMissing");
                self.policy.note_signed_in();
                self.sink.changed(SignInChange::SignedIn);
            }
            live
        };
        if !committed {
            self.take_back_token(sign_outs).await;
            return Err(FinalizeError::Superseded);
        }
        // Committed: only a sign-out undoes it from here, a newer attempt does not.
        let name = self.resolve_profile(&done, sign_outs).await;
        if self.sign_out_count() != sign_outs {
            return Err(FinalizeError::Superseded);
        }
        log::info!("Steam auth complete (rust sign-in)");
        Ok(name)
    }

    /// Deletes the token a sign-in that did not complete stored: a superseded finalise whose write landed, or a
    /// write that landed after [`TOKEN_WRITE_BOUND_MS`]. A refused delete is logged, and the user is told only
    /// when a sign-out happened since `sign_outs`.
    async fn take_back_token(&self, sign_outs: u64) {
        if let Err(reason) = self.token.clear().await {
            log::warn!(
                "Steam sign-in: the token of a sign-in that did not complete could not be removed ({})",
                failure_word(reason)
            );
            // Only after a sign-out is there a signed-out account whose token is still stored. After a newer
            // start the newer attempt's own write replaces the slot, so there is nothing to tell.
            if self.sign_out_count() != sign_outs {
                self.sink.token_notice(TokenNotice::NotRemoved);
            }
        }
    }

    /// `resolveProfile`: the lease, the persona name bounded at 5 s, the `userData` write (only while not
    /// signed out).
    async fn resolve_profile(&self, done: &DoneInfo, sign_outs: u64) -> String {
        let mut persona = done
            .account_name
            .clone()
            .unwrap_or_else(|| FALLBACK_USERNAME.to_string());
        let mut steam_id = done.steam_id.clone().unwrap_or_default();
        if let AcquireReply::Granted(grant) = self
            .policy
            .acquire_with_token("login", done.refresh_token.clone())
            .await
        {
            if let Ok(numeric) = grant.steam_id.parse::<u64>() {
                if steam_id.is_empty() {
                    steam_id = grant.steam_id.clone();
                }
                let read = tokio::time::timeout(
                    Duration::from_millis(SIGN_IN_PERSONA_TIMEOUT_MS),
                    self.cm.personas(grant.lease_id, vec![numeric]),
                )
                .await;
                match read {
                    Ok(Ok(reply)) if reply["ok"].as_bool() == Some(true) => {
                        // The CM client reads the name with protobuf's empty default, so an empty one is no name, and
                        // the account name stays: the window takes the username of a `done` as the signed-in
                        // account's name and waits for ever on an empty one.
                        if let Some(name) = reply["result"]["personas"][grant.steam_id.as_str()]
                            ["player_name"]
                            .as_str()
                            .filter(|name| !name.is_empty())
                        {
                            persona = name.to_string();
                        }
                    }
                    _ => {
                        log::warn!("Steam sign-in: getPersonas failed, using the fallback username")
                    }
                }
            }
            self.policy.release(grant.lease_id).await;
        }
        {
            // The count check and the write in one hold of the state lock, for the same reason as the commit.
            let st = self.st();
            if st.sign_out_count == sign_outs {
                let mut user_data = Obj::new();
                user_data.insert_js("username", Json::Str(persona.clone()));
                user_data.insert_js("steamId", Json::Str(steam_id));
                self.config_set("userData", Json::Obj(user_data));
            }
        }
        persona
    }

    /// `finalizeInBackground`: a poll starts the finalise and answers at once. The first caller to start it
    /// records the outcome when it settles; a slot that is no longer the live one records nothing.
    fn finalize_in_background(
        self: &Arc<Self>,
        slot: &Arc<Slot>,
        done: Option<DoneInfo>,
        family: Family,
        what: &'static str,
    ) {
        let (memo, owner) = self.finalize(slot, done);
        if !owner {
            return;
        }
        let this = Arc::clone(self);
        let live = Arc::clone(slot);
        spawn_detached(
            REGISTRANT_FINALISE,
            Box::pin(async move {
                match memo.await {
                    Ok(username) => {
                        this.record_if_live(&live, family, SessionState::done(username));
                    }
                    Err(err) => {
                        log::error!("{what} finalization failed ({})", err.name());
                        this.record_if_live(&live, family, SessionState::new(SessionStatus::Error));
                    }
                }
            }),
        );
    }

    /// `rustWaitSettle`: waits (1 s reads) until the flow is done or errored, finalising on done. Holds a
    /// registrant for the wait and stops on the shutdown token. Every write into the credential state goes
    /// through [`SignIn::record_if_live`]: a wait whose flow was superseded still answers its own caller
    /// `error`, but writes nothing into the newer attempt's state (quick 261203-a4k).
    async fn wait_settle(self: &Arc<Self>, slot: &Arc<Slot>) -> SessionState {
        let _registrant = shutdown::global().register(REGISTRANT_WAIT);
        let token = shutdown::global().token();
        tokio::select! {
            settled = self.wait_settle_loop(slot) => settled,
            () = token.cancelled() => {
                self.record_if_live(slot, Family::Cred, SessionState::new(SessionStatus::Error));
                SessionState::new(SessionStatus::Error)
            }
        }
    }

    async fn wait_settle_loop(self: &Arc<Self>, slot: &Arc<Slot>) -> SessionState {
        for _ in 0..RUST_WAIT_MAX_ITERATIONS {
            if !self.is_current(slot) {
                return SessionState::new(SessionStatus::Error);
            }
            match self.read_flow_status(slot).await {
                read @ (FlowRead::Finalizing | FlowRead::Status(FlowStatus::Done(_))) => {
                    let done = match read {
                        FlowRead::Status(FlowStatus::Done(info)) => Some(info),
                        _ => None,
                    };
                    let (memo, _) = self.finalize(slot, done);
                    return match memo.await {
                        Ok(username) => {
                            self.record_if_live(
                                slot,
                                Family::Cred,
                                SessionState::done(username.clone()),
                            );
                            SessionState::done(username)
                        }
                        Err(err) => {
                            log::error!(
                                "Steam credential auth finalization failed ({})",
                                err.name()
                            );
                            self.record_if_live(
                                slot,
                                Family::Cred,
                                SessionState::new(SessionStatus::Error),
                            );
                            SessionState::new(SessionStatus::Error)
                        }
                    };
                }
                FlowRead::Status(FlowStatus::Error { reason, eresult }) => {
                    if self.record_if_live(
                        slot,
                        Family::Cred,
                        SessionState::new(SessionStatus::Error),
                    ) {
                        log_flow_error(
                            "Steam credential session error",
                            reason.as_deref(),
                            eresult,
                        );
                    } else {
                        // The CM's `cancelled` for a flow the user left is not a failure worth an error line.
                        log::info!(
                            "Steam credential wait: the answer of a sign-in attempt that is no longer live was dropped"
                        );
                    }
                    return SessionState::new(SessionStatus::Error);
                }
                FlowRead::Status(_) => {}
            }
            tokio::time::sleep(Duration::from_millis(RUST_WAIT_INTERVAL_MS)).await;
        }
        self.record_if_live(slot, Family::Cred, SessionState::new(SessionStatus::Error));
        SessionState::new(SessionStatus::Error)
    }

    // -- QR -------------------------------------------------------------------------------------

    /// `startQRLogin`.
    pub async fn start_qr(self: &Arc<Self>) -> QrReply {
        log::info!("Steam QR login: attempt starting");
        let attempt = self.begin_attempt(Family::Qr);
        let reply = match self.cm.signin_qr_start().await {
            Ok(reply) => reply,
            Err(_) => {
                log::error!("Steam startQRLogin failed");
                self.fail_attempt(attempt, Family::Qr);
                return QrReply::bare(ReplyStatus::Error);
            }
        };
        let named = non_empty(&reply["flowId"]);
        let (Some(flow_id), Some(challenge_url)) =
            (named.clone(), non_empty(&reply["challengeUrl"]))
        else {
            log::error!("Steam QR login: Rust returned no flow");
            // A reply that names a flow but gives no challenge leaves that flow polling Steam until its own
            // deadline: cancel it. By flow id, so it is right whether or not a newer start has taken over
            // (quick 261203-chx).
            if let Some(flow_id) = named {
                self.cancel_flow(flow_id);
            }
            self.fail_attempt(attempt, Family::Qr);
            return QrReply::bare(ReplyStatus::Error);
        };
        let slot = Slot::new(flow_id.clone(), Some(challenge_url.clone()));
        if !self.install_if_newest(attempt, slot) {
            // A newer start or a sign-out took over while this one was in flight: its flow is nobody's, so cancel
            // it by id and leave the state to the newer attempt (quick 261203-nwv).
            log::info!(
                "Steam QR login: start answered after a newer sign-in attempt or a sign-out; its flow was cancelled"
            );
            self.cancel_flow(flow_id);
            return QrReply::bare(ReplyStatus::Error);
        }
        QrReply {
            status: ReplyStatus::Done,
            username: None,
            challenge_url: Some(challenge_url),
            approved: false,
        }
    }

    /// `pollQRLogin`. A poll that reads `done` answers at once, `waiting` with `approved`: the finalise runs in the
    /// background, the state stays `waiting` while it runs, and a later poll reads `done` with the username from
    /// the session state once it has settled (quick 261203-chx). A poll whose flow is no longer the live one when
    /// its status read lands changes nothing and answers from the state (see the check below).
    pub async fn poll_qr(self: &Arc<Self>) -> QrReply {
        let (slot, known) = {
            let st = self.st();
            (st.session.clone(), st.qr.clone())
        };
        let from_state = |state: &SessionState| match state.status {
            SessionStatus::Done => QrReply {
                status: ReplyStatus::Done,
                username: state.username.clone(),
                challenge_url: None,
                approved: false,
            },
            other => QrReply::bare(other.into()),
        };
        let Some(slot) = slot else {
            return from_state(&known);
        };
        if known.status != SessionStatus::Waiting {
            return from_state(&known);
        }
        let read = self.read_flow_status(&slot).await;
        // The slot can stop being the live one during that await: a newer start (a click, or the window's own
        // 110 s refresh) or a sign-out drops it, resets `qr` to `waiting` and cancels the flow, and the CM then
        // answers `cancelled` for it. Whatever the late read brought belongs to an attempt that is over, so it
        // is dropped and the poll answers from the state. The check and every write it guards are ONE hold of
        // the state lock: a start on another thread cannot land between them.
        let mut st = self.st();
        if !st.is_live(&slot) {
            let now = st.qr.clone();
            drop(st);
            log::info!(
                "Steam QR poll: the answer of a QR attempt that is no longer live was dropped"
            );
            return from_state(&now);
        }
        // The finalise is started after the lock is released: it takes the same non-reentrant lock.
        let mut finalise: Option<Option<DoneInfo>> = None;
        let done_branch: Option<Option<DoneInfo>> = match &read {
            FlowRead::Finalizing => Some(None),
            FlowRead::Status(FlowStatus::Done(info)) => Some(Some(info.clone())),
            FlowRead::Status(_) => None,
        };
        let out = if let Some(done) = done_branch {
            if st.qr.status == SessionStatus::Waiting {
                // The state is left `waiting`: it moves to `done`, with the username, only after the finalise. The
                // finalise is started by the first poll to get here (see `finalize`).
                finalise = Some(done);
                QrReply {
                    approved: true,
                    ..QrReply::bare(ReplyStatus::Waiting)
                }
            } else {
                // An overlapping poll's finalise has settled: answer what it recorded.
                from_state(&st.qr)
            }
        } else if let FlowRead::Status(FlowStatus::Error { reason, eresult }) = &read {
            log_flow_error("Steam QR session error", reason.as_deref(), *eresult);
            st.qr = SessionState::new(SessionStatus::Error);
            QrReply::bare(ReplyStatus::Error)
        } else {
            let mut out = QrReply::bare(ReplyStatus::Waiting);
            if let FlowRead::Status(FlowStatus::Waiting {
                challenge_url: Some(url),
            }) = &read
            {
                // The slot inside the state lock: the order `view` already uses.
                let mut inner = slot.lock();
                if inner.last_challenge_url.as_deref() != Some(url.as_str()) {
                    inner.last_challenge_url = Some(url.clone());
                    out.challenge_url = Some(url.clone());
                }
            }
            out
        };
        // The flow's own word: an approved poll logs `done`, as the recordings do.
        let out_status = match out.status {
            ReplyStatus::Done => SessionStatus::Done,
            ReplyStatus::Error => SessionStatus::Error,
            _ if out.approved => SessionStatus::Done,
            _ => SessionStatus::Waiting,
        };
        if st.qr_last_logged != Some(out_status) {
            log::info!(
                "Steam QR poll: status {} -> {}",
                st.qr_last_logged.map_or("none", SessionStatus::as_str),
                out_status.as_str()
            );
            st.qr_last_logged = Some(out_status);
        }
        drop(st);
        if let Some(done) = finalise {
            self.finalize_in_background(&slot, done, Family::Qr, "Steam QR auth");
        }
        out
    }

    // -- credentials ----------------------------------------------------------------------------

    /// `startCredentialLogin`. `guard_required` answers at once; a flow that is waiting and not approvable is
    /// waited on (up to 200 reads, 1 s apart) and answers `done` or `error`.
    pub async fn start_credentials(self: &Arc<Self>, args: CredentialArgs) -> CredentialReply {
        let attempt = self.begin_attempt(Family::Cred);
        let reply = match self
            .cm
            .signin_credentials_start(args.account_name, args.password)
            .await
        {
            Ok(reply) => reply,
            Err(_) => {
                log::error!("Steam startCredentialLogin failed");
                self.fail_attempt(attempt, Family::Cred);
                return CredentialReply::bare(ReplyStatus::Error);
            }
        };
        let status = reply["status"].as_str();
        let named = non_empty(&reply["flowId"]);
        let Some(flow_id) = named
            .clone()
            .filter(|_| matches!(status, Some("guardRequired" | "waiting")))
        else {
            log_flow_error(
                "Steam credential login failed",
                reply["reason"].as_str(),
                reply["eresult"].as_i64(),
            );
            // A reply that names a flow with a status that is not a usable one leaves that flow open: cancel it
            // (quick 261203-chx). The CM client answers `guardRequired` or `waiting` only today, so this is
            // reached by a CM that answers more, not by a real sign-in yet.
            if let Some(flow_id) = named {
                self.cancel_flow(flow_id);
            }
            self.fail_attempt(attempt, Family::Cred);
            return CredentialReply::bare(ReplyStatus::Error);
        };
        let slot = Slot::new(flow_id.clone(), None);
        if !self.install_if_newest(attempt, Arc::clone(&slot)) {
            // As in `start_qr`: a start answered after a newer attempt or a sign-out cancels its flow by id, and
            // never reaches the guard answer or the settle wait (quick 261203-nwv).
            log::info!(
                "Steam credential login: start answered after a newer sign-in attempt or a sign-out; its flow was cancelled"
            );
            self.cancel_flow(flow_id);
            return CredentialReply::bare(ReplyStatus::Error);
        }
        let can_approve = reply["canApprove"].as_bool() == Some(true);
        if status == Some("guardRequired") {
            log::info!("Steam Guard required for credential login");
            let code_type = match reply["guardType"].as_str() {
                Some("email") => Some(GuardCodeType::Email),
                Some("device") => Some(GuardCodeType::Device),
                _ => None,
            };
            return CredentialReply {
                status: ReplyStatus::GuardRequired,
                username: None,
                can_approve: Some(can_approve),
                code_type,
                approved: false,
            };
        }
        if can_approve {
            // Approve-only account: the window's credential poll completes the flow when the user approves.
            log::info!("Steam sign-in awaiting mobile approval");
            return CredentialReply {
                status: ReplyStatus::GuardRequired,
                username: None,
                can_approve: Some(true),
                code_type: None,
                approved: false,
            };
        }
        let settled = self.wait_settle(&slot).await;
        CredentialReply {
            status: settled.status.into(),
            username: settled.username,
            can_approve: None,
            code_type: None,
            approved: false,
        }
    }

    /// `pollCredentialLogin`. Like [`SignIn::poll_qr`], a poll whose flow is no longer the live one when its
    /// status read lands changes nothing and answers from the state (quick 261203-a4k), and a poll that reads
    /// `done` answers `waiting` with `approved` until the finalise has settled (quick 261203-chx).
    pub async fn poll_credentials(self: &Arc<Self>) -> CredentialReply {
        let (slot, known) = {
            let st = self.st();
            (st.session.clone(), st.cred.clone())
        };
        let from_state = |state: &SessionState| CredentialReply {
            status: state.status.into(),
            username: state.username.clone(),
            can_approve: None,
            code_type: None,
            approved: false,
        };
        let Some(slot) = slot else {
            return from_state(&known);
        };
        if known.status != SessionStatus::Waiting {
            return from_state(&known);
        }
        let read = self.read_flow_status(&slot).await;
        // The slot can stop being the live one during that await; see `poll_qr` for why the late answer is
        // dropped. The check and every write it guards are ONE hold of the state lock.
        let mut st = self.st();
        if !st.is_live(&slot) {
            let now = st.cred.clone();
            drop(st);
            log::info!(
                "Steam credential poll: the answer of a sign-in attempt that is no longer live was dropped"
            );
            return from_state(&now);
        }
        // The finalise is started after the lock is released: it takes the same non-reentrant lock.
        let mut finalise: Option<Option<DoneInfo>> = None;
        let out = match read {
            FlowRead::Finalizing | FlowRead::Status(FlowStatus::Done(_)) => {
                let done = match read {
                    FlowRead::Status(FlowStatus::Done(info)) => Some(info),
                    _ => None,
                };
                if st.cred.status == SessionStatus::Waiting {
                    // The state is left `waiting` until the finalise has settled (see `poll_qr`).
                    finalise = Some(done);
                    CredentialReply {
                        approved: true,
                        ..CredentialReply::bare(ReplyStatus::Waiting)
                    }
                } else {
                    from_state(&st.cred)
                }
            }
            FlowRead::Status(FlowStatus::Error { reason, eresult }) => {
                log_flow_error("Steam credential session error", reason.as_deref(), eresult);
                st.cred = SessionState::new(SessionStatus::Error);
                CredentialReply::bare(ReplyStatus::Error)
            }
            FlowRead::Status(_) => CredentialReply::bare(ReplyStatus::Waiting),
        };
        drop(st);
        if let Some(done) = finalise {
            self.finalize_in_background(&slot, done, Family::Cred, "Steam credential auth");
        }
        out
    }

    /// `submitSteamGuardCode`.
    pub async fn submit_guard(self: &Arc<Self>, args: GuardArgs) -> GuardReply {
        let slot = self.st().session.clone();
        let Some(slot) = slot else {
            log::warn!("submitSteamGuardCode called but no active session");
            return GuardReply::Error {
                reason: GuardFailure::Expired,
            };
        };
        // 5-character email codes may arrive lowercase.
        let normalized = args.code.trim().to_uppercase();
        let reply = match self
            .cm
            .signin_guard_submit(slot.flow_id.clone(), normalized)
            .await
        {
            Ok(reply) => reply,
            Err(_) => {
                log::error!("Steam guard code submission failed");
                return GuardReply::Error {
                    reason: GuardFailure::Failed,
                };
            }
        };
        if reply["ok"].as_bool() == Some(false) {
            let kind = reply["kind"].as_str();
            let eresult = reply["eresult"].as_i64();
            log::error!(
                "Steam guard code submission failed: {} EResult={}",
                kind.unwrap_or("error"),
                eresult.map_or_else(|| "unknown".to_string(), |n| n.to_string())
            );
            let reason = if kind == Some("unknownFlow") {
                GuardFailure::Expired
            } else if kind == Some("eresult")
                && eresult.is_some_and(|n| WRONG_GUARD_CODE_ERESULTS.contains(&n))
            {
                GuardFailure::WrongCode
            } else {
                GuardFailure::Failed
            };
            return GuardReply::Error { reason };
        }
        let settled = self.wait_settle(&slot).await;
        // A settle error means the flow ended (denied, timed out, superseded or finalisation failed).
        match settled.status {
            SessionStatus::Done => GuardReply::Done {
                username: settled.username,
            },
            _ => GuardReply::Error {
                reason: GuardFailure::Expired,
            },
        }
    }

    // -- sign-out -------------------------------------------------------------------------------

    /// `SteamUser.logout` (its Rust half): the fence first, before any await, then the local sign-out, and the
    /// network logoff last (90 WR-05). The anonymous close is issued, not awaited. There is no await between the
    /// trigger reset and the token clear, so the first poll of this future has always deleted the three config
    /// keys and issued the Keychain delete: a shutdown that cuts it later leaves nobody signed in. (The
    /// TypeScript awaited the CM logout first; the replays expect this order as a documented delta.)
    pub async fn sign_out(self: &Arc<Self>) {
        // A logon already in flight must not open a session for the account being signed out; moves the epoch.
        self.policy.sign_out_fence();
        // The one anonymous-session close.
        let cm = Arc::clone(&self.cm);
        spawn_detached(
            REGISTRANT_ANON_CLOSE,
            Box::pin(async move {
                if cm.anon_close("logout".to_string()).await.is_err() {
                    log::warn!("Steam: the anonymous session close failed");
                }
            }),
        );
        // The sign-in slot reset: every field back to its initial value, the live flow cancelled.
        let dropped = {
            let mut st = self.st();
            st.sign_out_count += 1;
            st.attempt += 1;
            let dropped = st.session.take();
            st.qr = SessionState::new(SessionStatus::Waiting);
            st.qr_last_logged = None;
            // Both states reset to `waiting` (quick 261203-chx; the TypeScript reset the credential state to
            // `error`, a recorded D-18 todo). That is enough: the live flow is gone, so a poll before the next
            // start belongs to no attempt and must not answer `error` for a flow nobody started. No window can be
            // polling a credential attempt across a sign-out either: the one caller of `logoutSteam` is the Login
            // tile, which is behind the modal sign-in dialog.
            st.cred = SessionState::new(SessionStatus::Waiting);
            dropped
        };
        if let Some(slot) = dropped {
            self.cancel_flow(slot.flow_id.clone());
        }
        self.trigger.reset();
        // The session keys first, then the token: a cut during a slow Keychain call must not leave `isLoggedIn`
        // behind. A refused Keychain delete does NOT undo the sign-out: keeping the account signed in because the
        // Keychain refused would leave the user with no way out. The answer is kept and acted on below.
        self.config_delete("isLoggedIn");
        self.config_delete("userData");
        // A signed-out session has no credential to be missing.
        self.config_delete("credentialsMissing");
        // Through the cache (invalidated first).
        let cleared = self.token.clear().await;
        self.sink.changed(SignInChange::SignedOut);
        log::info!("Logging user out from Steam");
        if let Err(reason) = cleared {
            // The token left behind is never read or used while signed out: every reader (the session policy, the
            // boot probe) asks `isLoggedIn` first, and only a sign-in whose own token write the store confirmed
            // sets it again, and that write replaces the leftover. What remains is a live credential on this
            // computer that the user was told is gone, so they are told.
            log::warn!(
                "Steam sign-out: the stored sign-in could not be removed ({})",
                failure_word(reason)
            );
            self.sink.token_notice(TokenNotice::NotRemoved);
        }
        // Best effort, and last: nothing local waits for the network.
        if self.cm.session_logout().await.is_err() {
            log::warn!("Steam: the Rust CM logout failed");
        }
    }

    /// [`SignIn::sign_out`] as the `logoutSteam` send runs it (90-15, G-30-01: fire and forget): the work holds a
    /// `gamelib_core::shutdown::global()` registrant for exactly as long as it is in flight and stops on the shutdown
    /// token, so an exit neither waits on it past the drain budget nor loses a registrant. `true` when the sign-out
    /// ran to its end. `false` when the shutdown cut the network logoff (or a Keychain delete already issued, which
    /// holds its own registrant and finishes), not the sign-out: the local half is done by the first poll, and the
    /// select polls the sign-out first so that poll happens even when the token is already cancelled. A token
    /// cancelled that early also means the Keychain delete is refused.
    pub async fn sign_out_until_shutdown(self: &Arc<Self>) -> bool {
        let _registrant = shutdown::global().register(REGISTRANT_SIGN_OUT);
        let token = shutdown::global().token();
        tokio::select! {
            biased;
            () = self.sign_out() => true,
            () = token.cancelled() => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_and_guard_args_never_print_their_secrets() {
        let args = CredentialArgs {
            account_name: "synthetic-account".to_string(),
            password: "fake-password-0001".to_string(),
        };
        let guard = GuardArgs {
            code: "KQM4F".to_string(),
        };
        let text = format!("{args:?} {guard:?}");
        for secret in ["fake-password-0001", "KQM4F", "synthetic-account"] {
            assert!(!text.contains(secret), "{text}");
        }
        let done = DoneInfo {
            refresh_token: "fake-refresh-token-0001".to_string(),
            account_name: Some("synthetic-account".to_string()),
            steam_id: None,
        };
        let text = format!("{done:?} {:?}", FlowStatus::Done(done.clone()));
        assert!(!text.contains("fake-refresh-token"), "{text}");
        assert!(!text.contains("synthetic-account"), "{text}");
    }

    #[test]
    fn a_reply_omits_an_absent_field_as_the_typescript_json_does() {
        assert_eq!(
            QrReply::bare(ReplyStatus::Waiting).to_wire(),
            json!({ "status": "waiting" })
        );
        assert_eq!(
            CredentialReply {
                status: ReplyStatus::GuardRequired,
                username: None,
                can_approve: Some(false),
                code_type: Some(GuardCodeType::Email),
                approved: false,
            }
            .to_wire(),
            json!({ "status": "guard_required", "canApprove": false, "codeType": "email" })
        );
        assert_eq!(
            GuardReply::Error {
                reason: GuardFailure::WrongCode
            }
            .to_wire(),
            json!({ "status": "error", "reason": "wrongCode" })
        );
    }

    #[test]
    fn a_done_status_without_a_token_is_an_error_and_an_unknown_word_reads_as_waiting() {
        assert!(matches!(
            FlowStatus::parse(&json!({ "status": "done" })),
            FlowStatus::Error { .. }
        ));
        assert!(matches!(
            FlowStatus::parse(&json!({ "status": "guardRequired" })),
            FlowStatus::Other
        ));
        assert!(matches!(
            FlowStatus::parse(&json!({ "status": "waiting", "challengeUrl": "" })),
            FlowStatus::Waiting {
                challenge_url: None
            }
        ));
    }
}
