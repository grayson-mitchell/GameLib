//! The seams the Phase 90 Rust plans implement or consume. Every method that can wait returns a boxed
//! future, so a port is a trait object and no new crate is needed.
//!
//! What implements them: [`SteamCmPort`](crate::cm::SteamCmPort) is the production [`CmPort`]; the shell
//! (90-14) implements [`TokenSource`] over the Keychain, [`ConfigPort`] over the `steam_store` document,
//! [`SignInSink`] over the sign-in probe, [`SpawnPort`] over `gamelib-proc`; `Owner` implements
//! [`OwnerPort`] here. The tests use scripted ports (`tests/common`).
//!
//! Secret hygiene (T-28-04): no trait here derives `Debug`, and no method's argument (a token, a password,
//! a guard code, a key) is ever formatted into a log line or an error.

use std::path::Path;
use std::time::Duration;

use futures_util::future::BoxFuture;
use gamelib_steamcm::session::RestoreTrigger;
use gamelib_steamlib::owner::Owner;
use gamelib_steamlib::reconcile::{ReconcileInput, ReconcileReply};
use gamelib_steamlib::refresh::{RefreshInput, RefreshReply};
use gamelib_store::json::Json;
use serde_json::Value;

/// The wall clock the services read (`gamelib-core`'s seam). Ticks and timeouts use `tokio::time`.
pub use gamelib_core::clock::Clock;

/// A boxed, sendable future: the shape every async port method returns.
pub type PortFuture<'a, T> = BoxFuture<'a, T>;

/// The CM client. Each method is named after its rustInvoke channel minus the `steamcm_` prefix, so a
/// scripted port maps a call to a recorded `steamcm_<method>` entry 1:1 (the one exception is
/// [`CmPort::shutdown_all`], below). A reply is the facade's `Value` (a CM failure is a typed
/// `{ok:false, kind}`, never an `Err`); an `Err` is an infrastructure refusal such as
/// `steamcm:nested-runtime` or `steamcm:join`.
pub trait CmPort: Send + Sync + 'static {
    /// `steamcm_configure`: idempotent, the first folder wins.
    fn configure(&self, app_folder: String) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_session_acquire`. The refresh token is a secret.
    fn session_acquire(
        &self,
        refresh_token: String,
        reason: String,
        logon_id: u32,
    ) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_session_acquire_open`.
    fn session_acquire_open(&self, reason: String) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_session_release`.
    fn session_release(&self, lease_id: u32) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_session_ensure_connected`.
    fn session_ensure_connected(&self) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_session_logout`.
    fn session_logout(&self) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_session_status`.
    fn session_status(&self) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_licenses`.
    fn licenses(&self, lease_id: u32) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_personas`. The ids are the wire's decimal strings in the TS call; a scripted port renders
    /// them so.
    fn personas(&self, lease_id: u32, steam_ids: Vec<u64>)
        -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_redeem_key`. The product key is a secret.
    fn redeem_key(&self, lease_id: u32, key: String) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_anon_close`.
    fn anon_close(&self, reason: String) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_signin_qr_start`.
    fn signin_qr_start(&self) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_signin_credentials_start`. The password is a secret.
    fn signin_credentials_start(
        &self,
        account_name: String,
        password: String,
    ) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_signin_guard_submit`. The code is a secret.
    fn signin_guard_submit(
        &self,
        flow_id: String,
        code: String,
    ) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_signin_status`.
    fn signin_status(&self, flow_id: String) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_signin_cancel`.
    fn signin_cancel(&self, flow_id: String) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_wrap_restore_if_owed`.
    fn wrap_restore_if_owed(
        &self,
        trigger: RestoreTrigger,
    ) -> PortFuture<'_, Result<Value, String>>;
    /// `steamcm_refresh`, the whole Refresh. The argument is the rustInvoke wire object, so a scripted port
    /// compares it to the recorded one directly; the production port parses it as `RefreshArgs` and answers
    /// `steamcm_refresh:bad-args` when it does not.
    fn refresh(&self, args: Value) -> PortFuture<'_, Result<Value, String>>;
    /// Cancel the sign-in flows, close the anonymous connection and the session, and pay any owed
    /// go-online, within `bound`. Replies `{"restore": <outcome>}`, the shape of `steamcm_session_shutdown`,
    /// which is the channel a scripted port records it under (`{boundMs}` for the argument): the native exit
    /// path wants the whole-core shutdown, the sidecar's channel closed only the session.
    fn shutdown_all(&self, bound: Duration) -> PortFuture<'_, Result<Value, String>>;
}

/// Why a token read, write or clear produced nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenFailure {
    /// The Keychain did not answer in time (a prompt waiting on a person).
    Timeout,
    /// The secure store is unreachable or refused.
    Unavailable,
}

/// Where the Steam refresh token lives (the slot store). Every method can wait on a person answering a
/// prompt, so each is a future; an `Err` is a fixed category, never a value or an OS message.
pub trait TokenSource: Send + Sync + 'static {
    /// The stored refresh token, or `None` when the slot is empty. `trigger` is the label of what asked
    /// (the auth trigger's word), carried to the log line and nowhere else.
    fn read(&self, trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>>;
    /// Stores the refresh token. The value is a secret.
    fn write(&self, token: String) -> PortFuture<'_, Result<(), TokenFailure>>;
    /// Deleting an empty slot is success.
    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>>;
}

/// The source a context has until the shell's is wired in: nothing is readable or writable.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableTokenSource;

impl TokenSource for UnavailableTokenSource {
    fn read(&self, _trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>> {
        Box::pin(async { Err(TokenFailure::Unavailable) })
    }
    fn write(&self, _token: String) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async { Err(TokenFailure::Unavailable) })
    }
    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async { Err(TokenFailure::Unavailable) })
    }
}

/// The `steam_store/config.json` document, by top-level key. The shell applies every change through the
/// `StoreHost` with origin Rust, so the sidecar's mirror and the renderer hear it.
pub trait ConfigPort: Send + Sync + 'static {
    /// The value at `key`, or `None` when absent (or the document is unreadable).
    fn get(&self, key: &str) -> Option<Json>;
    /// Persists `value` at `key`. Setting the value it already holds writes nothing.
    fn set(&self, key: &str, value: Json) -> Result<(), String>;
    /// Deleting an absent key is success.
    fn delete(&self, key: &str) -> Result<(), String>;
}

/// What a sign-in probe verdict says. The three words of the TS `SignInProbeOutcome`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Healthy,
    Expired,
    Unknown,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Healthy => "healthy",
            Outcome::Expired => "expired",
            Outcome::Unknown => "unknown",
        }
    }
}

/// What the services tell the sign-in probe owner. Labels only: nothing here carries a token, an account
/// name or a SteamID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInChange {
    /// `noteSignInSucceeded('steam')`.
    SignedIn,
    /// `noteSignedOut('steam')`.
    SignedOut,
    /// `applySignInVerdict` with this outcome (the boot probe's answer).
    Verdict(Outcome),
}

/// What the user has to be told about the token store (quick 261203-a4l). Two fixed values: no token, no account
/// name and no reason text travels with them, so a sink can show or log one without a secret reaching it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenNotice {
    /// The token of a sign-in could not be stored, so the sign-in was not completed.
    NotSaved,
    /// The stored token could not be deleted: the account is signed out, the token is still in the store.
    NotRemoved,
}

impl TokenNotice {
    /// The fixed word of a notice, for a log line.
    pub fn as_str(self) -> &'static str {
        match self {
            TokenNotice::NotSaved => "not-saved",
            TokenNotice::NotRemoved => "not-removed",
        }
    }
}

/// The sign-in probe owner's side of the services (the TS `signIn.outcomes` and `applySignInVerdict`), and the
/// way the services reach the user about the token store.
pub trait SignInSink: Send + Sync + 'static {
    fn changed(&self, change: SignInChange);

    /// The token store refused a write or a delete the user is owed an answer about ([`TokenNotice`]). The
    /// finalise of a sign-in runs in the background and returns nothing to the shell, so this is the one path
    /// both notices take. Required, with no default body: a sink that stays silent has to say so.
    fn token_notice(&self, notice: TokenNotice);
}

/// The frontend push, `gamelib-core`'s `FrontendEmitter` shape: `emit(channel, args)` reaches the renderer
/// as the same `{ channel, args }` payload the sidecar relay sends. Anything that is a `FrontendEmitter`
/// is an `Emitter`.
pub trait Emitter: Send + Sync + 'static {
    fn emit(&self, channel: &str, args: Vec<Value>);
}

impl<T: gamelib_core::emitter::FrontendEmitter + ?Sized> Emitter for T {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        gamelib_core::emitter::FrontendEmitter::emit(self, channel, args);
    }
}

/// The 89 Steam library owner, as the services use it. `Owner` implements it below; a test fake
/// implements it too, so no service needs a store and a runtime to be tested.
pub trait OwnerPort: Send + Sync + 'static {
    /// Applies one Refresh result. An `Err` is the owner refusing the write (the Refresh reports
    /// `sync-failed` and the shim rethrows); the production owner never refuses.
    fn apply_refresh(&self, input: RefreshInput) -> Result<RefreshReply, String>;
    /// One reconcile pass.
    fn reconcile(&self, input: ReconcileInput) -> PortFuture<'_, ReconcileReply>;
    /// The last Refresh time, if one is recorded.
    fn synced_at(&self) -> Option<u64>;
    /// Every appId the library holds, in order.
    fn game_ids(&self) -> Vec<String>;
    /// Every entry the library holds, in order: the Refresh's `previousGames`.
    fn games(&self) -> Vec<Json>;
    /// The `steam_metadata` entry for `app_id`, when the store is readable and holds one.
    fn metadata_store(&self, app_id: &str) -> Option<Json>;
    /// The arch check for native installs a reconcile just found on macOS (`verifyFlippedNative`): skip the apps
    /// with an active install poll, then ask the owner's `mac_arch` op and steampoll's verdict. The shell
    /// implements it (90-14); the bare [`Owner`] cannot read the poll status, so its own implementation does
    /// nothing and a production [`OwnerPort`] wraps it.
    fn verify_flipped_native(&self, app_ids: Vec<String>) -> PortFuture<'_, ()>;
}

impl OwnerPort for Owner {
    fn apply_refresh(&self, input: RefreshInput) -> Result<RefreshReply, String> {
        Ok(Owner::apply_refresh(self, input))
    }
    fn reconcile(&self, input: ReconcileInput) -> PortFuture<'_, ReconcileReply> {
        Box::pin(Owner::reconcile(self, input))
    }
    fn synced_at(&self) -> Option<u64> {
        Owner::synced_at(self)
    }
    fn game_ids(&self) -> Vec<String> {
        Owner::snapshot(self)
            .games
            .iter()
            .filter_map(|g| gamelib_steamlib::entry::app_id_of(g).map(str::to_string))
            .collect()
    }
    fn games(&self) -> Vec<Json> {
        Owner::snapshot(self).games
    }
    fn metadata_store(&self, app_id: &str) -> Option<Json> {
        Owner::metadata_entry(self, app_id)
    }
    fn verify_flipped_native(&self, _app_ids: Vec<String>) -> PortFuture<'_, ()> {
        Box::pin(async {})
    }
}

/// The bridge launch-target backfill the Refresh runs on the CM path, after its apply (Phase 95, P-03). The shell
/// implements it over `gamelib-steambridge`, which sits above this crate, so this crate holds the seam and no
/// dependency on the bridge.
pub trait BridgeBackfill: Send + Sync + 'static {
    /// Records a launch target for every installed bridge app in `app_ids` that lacks one, from one bulk PICS read on
    /// the lease `lease_id` names, which the caller already holds. It acquires and releases no lease and never opens
    /// a logon. It is fail-soft: a failed read, an app with no answer and an absent bridge context each record
    /// nothing, and the answer is the count recorded (0 on any failure), never an error.
    fn backfill(&self, lease_id: u32, app_ids: Vec<String>) -> PortFuture<'_, usize>;
}

/// What a helper process did when it finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelperExit {
    /// The exit code, `None` when a signal ended it.
    pub code: Option<i32>,
}

/// Process and network work the shell does for the services: it implements this over `gamelib-proc`
/// (`SpawnClass::Helper`) and the system browser, so the crate itself spawns nothing (D-19).
pub trait SpawnPort: Send + Sync + 'static {
    /// Opens `url` in the system browser (`shell.openExternal`). An `Err` is a fixed category.
    fn open_url(&self, url: &str) -> Result<(), String>;
    /// Runs `program` with `argv` as a reaped helper and waits for it.
    fn spawn_helper<'a>(
        &'a self,
        program: &'a str,
        argv: &'a [String],
    ) -> PortFuture<'a, Result<HelperExit, String>>;
    /// Downloads `url` to `dest`, calling `progress(received, total)` as bytes arrive (`total` is `None`
    /// when the server sent no length). `Ok` means `dest` holds the whole file; on `Err`, or when the call is
    /// abandoned, `dest` is not touched. `ClientSetup::fetch_payload` relies on it before it launches the
    /// file, and the shell's port keeps it (a `.part` file, renamed only when whole).
    fn download<'a>(
        &'a self,
        url: &'a str,
        dest: &'a Path,
        progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
    ) -> PortFuture<'a, Result<(), String>>;
}
