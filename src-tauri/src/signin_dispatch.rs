//! The shell's sign-in owner (Phase 92.3, 92.3-08 built it, 92.3-14 switched it on, STO-03): the boot probe pass over five real
//! sources, the real flag store, the outcome map and the frame tap that feeds it.
//!
//! `gamelib-signin` holds the logic (epochs, the verdict table, the outcome map, the single-flight pass); this file is its
//! composition root in the shell:
//!
//! - [`ShellFlagStore`] reads and writes the persisted `expired` flag of Epic, GOG and Amazon through `gamelib-store` (a latch is
//!   `true`, a clear deletes the key, as the TypeScript did), and for Steam writes `credentialsMissing` by the one-way frame
//!   `steamCredentialsMissingChanged` (Decision D: `steamConfigStore` stays TypeScript until 98, so its listener landed in
//!   92.3-14 and is scheduled for deletion then). Humble is not a verdict store: Rust's Humble owner applies its own verdict.
//! - [`LegendarySource`], [`GogSource`], [`NileSource`], [`HumbleSource`] and [`SteamSource`] are the five `VerdictSource`s. Each
//!   calls its op in process through the dispatcher that owns it, on a short-lived thread of its own (the crates' synchronous
//!   entry points refuse a thread inside a runtime), and ends its run by the abort id `gamelib-signin` names (Humble and Steam
//!   run no abortable child).
//! - [`observe_frame`] is the tap in `engine_dispatch::send_frame_to_sidecar`: every sign-in frame Rust sends passes it. The GOG,
//!   Amazon and Humble frames are always consumed (the sidecar has no schema or listener for them since 92.3-14, so a forwarded one
//!   was refused as `no_schema`, 92.3 WR-01); only the Steam frame goes on, whose TypeScript listener drops the leases and does
//!   nothing else. While the owner is inactive (or not built) nothing is recorded: the first pass at [`activate`] re-derives the
//!   state. Once [`activate`] ran (at the sidecar's READY line, `sidecar.rs`) it notes `signedIn` and `signedOut` and applies a
//!   `verdict` (the Amazon library refresh's included) with the epoch captured at receipt.
//! - [`observe_connectivity`] and [`get_sign_in_probe_outcomes`] are the other two doors: the shell's connectivity owner
//!   (`connectivity_native.rs`, Phase 98 plan 09) feeds the pass's non-online to online edge, and the native
//!   `getSignInProbeOutcomes` invoke answers the outcome map.
//!
//! Shutdown contract: a pass holds one `gamelib_core::shutdown::global()` Registrant for exactly its in-flight time
//! (`gamelib_signin::run_pass`), every probe is bounded at 45 s with `abort()` on its source, and the token ends it. Building the
//! owner starts no pass, spawns nothing and waits on nothing.
//!
//! Logging: fixed labels only (`store:outcome` words, one fixed line for a dropped frame). The owner never reads, logs, stores or
//! forwards an account name, id, email or token from a frame or an answer (T-92.3-21).

use super::*;

use std::sync::atomic::{AtomicBool, Ordering};

use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_signin::source::{
    narrow_gog_answer, narrow_legendary_answer, probe_abort_id, BoxFuture,
};
use gamelib_signin::{
    apply_verdict, apply_verdict_then, flag_key, Epochs, FlagStore, Outcomes, Pass, PassDeps,
    ProbeAnswer, SignInProbeOutcome, SignInStore, SignInVerdict, SourceError, VerdictSource,
    VerdictStore, SIGN_IN_PROBE_OUTCOMES_CHANNEL,
};
use gamelib_store::host::Store;
use gamelib_store::json::Json;

/// The one-way frame that carries Steam's `credentialsMissing` flag to the TypeScript Steam config store (Decision D).
const STEAM_FLAG_FRAME: &str = "steamCredentialsMissingChanged";

/// The Steam config document's row and the keys the owner reads from it.
const STEAM_CONFIG_ROW: &str = "steam_store/config";
const IS_LOGGED_IN_KEY: &str = "isLoggedIn";

/// The one line a dropped sign-in frame leaves. Nothing from the frame is in it.
const FRAME_DROPPED_LINE: &str = "sign-in owner: dropped a sign-in frame that failed its checks";

/// The one owner, set once by [`install`].
static SIGNIN: OnceLock<Arc<SignInOwner>> = OnceLock::new();

/// Where a line goes (the shell logger in production, a recorder in a test). Only fixed labels are ever handed to it.
type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

/// Where a store's config document is opened from (the contexts in production, a temp store in a test).
type StoreOpen = Arc<dyn Fn(VerdictStore) -> Option<Arc<Store>> + Send + Sync>;

/// Where a one-way frame to the sidecar goes (`engine_dispatch::send_frame_to_sidecar` in production).
type FrameSink = Arc<dyn Fn(&str, Vec<Value>) + Send + Sync>;

// ---------------------------------------------------------------------------------------------------------------------
// The flag store
// ---------------------------------------------------------------------------------------------------------------------

/// The real `FlagStore`: `expired` in the legendary, GOG and nile config stores (`true` latches, `false` deletes the key), and
/// for Steam a read of `credentialsMissing` from the TypeScript config store plus a one-way frame for the write.
pub(crate) struct ShellFlagStore {
    open: StoreOpen,
    frames: FrameSink,
}

impl ShellFlagStore {
    fn new(open: StoreOpen, frames: FrameSink) -> ShellFlagStore {
        ShellFlagStore { open, frames }
    }

    /// The shell's own: stores opened through the installed contexts, the frame through the sidecar pipe.
    fn production() -> ShellFlagStore {
        ShellFlagStore::new(
            Arc::new(open_flag_store),
            Arc::new(engine_dispatch::send_frame_to_sidecar),
        )
    }
}

impl FlagStore for ShellFlagStore {
    fn expired(&self, store: VerdictStore) -> Option<bool> {
        match (self.open)(store)?.get(flag_key(store))? {
            Json::Bool(flag) => Some(flag),
            _ => None,
        }
    }

    fn set_expired(&self, store: VerdictStore, expired: bool) {
        if store == VerdictStore::Steam {
            // The TypeScript Steam config store is the one file; the write goes by its listener (92.3-14), never from here.
            (self.frames)(
                STEAM_FLAG_FRAME,
                vec![serde_json::json!({ "credentialsMissing": expired })],
            );
            return;
        }
        let Some(config) = (self.open)(store) else {
            return;
        };
        let key = flag_key(store);
        // A store that cannot be written keeps the flag it had: the next probe re-derives it.
        let _ = if expired {
            config.set(key, Json::Bool(true))
        } else {
            config.remove(key).map(|_| ())
        };
    }
}

/// The config document that holds `store`'s flag, through the installed contexts. `None` before they exist.
fn open_flag_store(store: VerdictStore) -> Option<Arc<Store>> {
    match store {
        VerdictStore::Legendary => {
            let ctx = legendary_dispatch::legendary_ctx()?;
            let engine = &ctx.launch.engine;
            let row = gamelib_store::table::row_for_key("legendary_store/config")?;
            let path = engine
                .paths
                .user_data
                .join("legendary_store")
                .join("config.json");
            engine.host.open_row(row, path).ok()
        }
        VerdictStore::Gog => {
            let ctx = gog_dispatch::gog_ctx()?;
            gamelib_gog::stores::store(ctx, gamelib_gog::stores::GogStore::Config).ok()
        }
        VerdictStore::Nile => {
            let ctx = nile_dispatch::nile_ctx()?;
            gamelib_nile::library::stores::config_store(ctx).ok()
        }
        VerdictStore::Steam => open_steam_config(),
    }
}

/// The TypeScript Steam config store, read only from here.
fn open_steam_config() -> Option<Arc<Store>> {
    let launch = launch_dispatch::launch_ctx()?;
    steaminstall_dispatch::open_steam_store(&launch.engine.paths.user_data, STEAM_CONFIG_ROW)
}

// ---------------------------------------------------------------------------------------------------------------------
// The outcome map's emitter
// ---------------------------------------------------------------------------------------------------------------------

/// The `FrontendEmitter` the outcome map publishes through: the renderer gets the same `signInProbeOutcomes` message the
/// TypeScript `SignInProbeOutcomes` pushed (`{ outcomes }`), so the frontend needs no change. Each publish also leaves one log
/// line of `store:outcome` labels.
pub(crate) struct ShellOutcomesEmitter {
    inner: Arc<dyn FrontendEmitter>,
    log: LogSink,
}

impl ShellOutcomesEmitter {
    fn new(inner: Arc<dyn FrontendEmitter>, log: LogSink) -> ShellOutcomesEmitter {
        ShellOutcomesEmitter { inner, log }
    }
}

impl FrontendEmitter for ShellOutcomesEmitter {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        if channel == SIGN_IN_PROBE_OUTCOMES_CHANNEL {
            (self.log)(&outcomes_line(&args));
        }
        self.inner.emit(channel, args);
    }
}

/// The log line of one publish: `sign-in outcomes: gog:healthy legendary:expired`. Only the five store names and the three
/// outcome words can appear, whatever the payload held.
fn outcomes_line(args: &[Value]) -> String {
    let mut labels = Vec::new();
    if let Some(Value::Object(map)) = args.first().and_then(|payload| payload.get("outcomes")) {
        for (store, outcome) in map {
            let (Some(store), Some(outcome)) = (store_name(store), outcome.as_str()) else {
                continue;
            };
            if word_outcome(outcome).is_some() {
                labels.push(format!("{store}:{outcome}"));
            }
        }
    }
    if labels.is_empty() {
        "sign-in outcomes: none".to_string()
    } else {
        format!("sign-in outcomes: {}", labels.join(" "))
    }
}

fn store_name(word: &str) -> Option<&'static str> {
    SignInStore::ALL
        .iter()
        .map(|store| store_word(*store))
        .find(|known| *known == word)
}

fn store_word(store: SignInStore) -> &'static str {
    match store {
        SignInStore::Legendary => "legendary",
        SignInStore::Gog => "gog",
        SignInStore::Nile => "nile",
        SignInStore::Humble => "humble",
        SignInStore::Steam => "steam",
    }
}

fn word_outcome(word: &str) -> Option<SignInProbeOutcome> {
    match word {
        "healthy" => Some(SignInProbeOutcome::Healthy),
        "expired" => Some(SignInProbeOutcome::Expired),
        "unknown" => Some(SignInProbeOutcome::Unknown),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The sources
// ---------------------------------------------------------------------------------------------------------------------

/// A signed-in read, run on a thread of its own.
type LoggedInCall = Arc<dyn Fn() -> Result<bool, SourceError> + Send + Sync>;
/// A probe, run on a thread of its own: the owning dispatcher's answer or its fixed error text.
type ProbeCall = Arc<dyn Fn() -> Result<Value, String> + Send + Sync>;
/// Ends the probe's run by its abort id. Best effort, never blocks the caller.
type AbortCall = Arc<dyn Fn() + Send + Sync>;

/// What one source calls. The production values go through the owning dispatcher; a test hands stubs.
#[derive(Clone)]
pub(crate) struct SourceCalls {
    logged_in: LoggedInCall,
    probe: ProbeCall,
    abort: AbortCall,
}

/// Runs `work` on a short-lived plain thread and awaits its answer. The crates' `dispatch_sync` refuses a thread inside a
/// runtime (`<op>:wrong-thread`), and `block_on` on a runtime thread would stall it, so every call goes through here. The
/// thread ends with its call; the pass's bound ends a call that overruns (by the abort id) and drops this future. A thread that
/// cannot start, or a call that panics, is a [`SourceError`].
fn on_plain_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> BoxFuture<'static, Result<T, SourceError>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let started = std::thread::Builder::new()
        .name("signin-source".to_string())
        .spawn(move || {
            drop(tx.send(work()));
        });
    Box::pin(async move {
        started.map_err(|_| SourceError)?;
        rx.await.map_err(|_| SourceError)
    })
}

fn logged_in_future(calls: &SourceCalls) -> BoxFuture<'static, Result<bool, SourceError>> {
    let call = calls.logged_in.clone();
    Box::pin(async move { on_plain_thread(move || call()).await? })
}

fn probe_future(
    calls: &SourceCalls,
    narrow: impl FnOnce(Result<Value, String>) -> Result<ProbeAnswer, SourceError> + Send + 'static,
) -> BoxFuture<'static, Result<ProbeAnswer, SourceError>> {
    let call = calls.probe.clone();
    Box::pin(async move {
        let answered = on_plain_thread(move || call()).await?;
        narrow(answered)
    })
}

/// Ends a run by its abort id on a thread of its own (`launch_runner_abort` is a synchronous entry), so the pass's bound never
/// waits on it. An id the launch context does not hold answers false and does nothing.
fn abort_by_id(id: &'static str) -> AbortCall {
    Arc::new(move || {
        drop(
            std::thread::Builder::new()
                .name("signin-abort".to_string())
                .spawn(move || {
                    drop(launch_dispatch::rpc_launch_runner_abort(&[
                        serde_json::json!(id),
                    ]));
                }),
        );
    })
}

fn abort_id_of(store: SignInStore) -> &'static str {
    probe_abort_id(store).unwrap_or("signin-probe-unnamed")
}

/// `Value::Bool` answers a signed-in read; anything else is a failed read (counted as signed out for this pass only).
fn bool_answer(answer: Result<Value, String>) -> Result<bool, SourceError> {
    match answer {
        Ok(Value::Bool(flag)) => Ok(flag),
        _ => Err(SourceError),
    }
}

/// A stored `isLoggedIn` as the TypeScript read it: `Boolean(get_nodefault('isLoggedIn'))`.
fn stored_flag_truthy(config: &Store) -> bool {
    config
        .get(IS_LOGGED_IN_KEY)
        .is_some_and(|value| gamelib_engine::jsutil::js_truthy(&value.to_value()))
}

/// Epic: `legendary_probe` (`narrow_legendary_answer`), signed in when legendary's `user.json` exists.
pub(crate) struct LegendarySource {
    calls: SourceCalls,
}

impl LegendarySource {
    pub(crate) fn production() -> LegendarySource {
        LegendarySource::with_calls(SourceCalls {
            logged_in: Arc::new(|| {
                bool_answer(legendary_dispatch::rpc_legendary_is_logged_in(&[]))
            }),
            probe: Arc::new(|| legendary_dispatch::rpc_legendary_probe(&[])),
            abort: abort_by_id(abort_id_of(SignInStore::Legendary)),
        })
    }

    pub(crate) fn with_calls(calls: SourceCalls) -> LegendarySource {
        LegendarySource { calls }
    }
}

impl VerdictSource for LegendarySource {
    fn store(&self) -> SignInStore {
        SignInStore::Legendary
    }

    fn is_logged_in(&self) -> BoxFuture<'_, Result<bool, SourceError>> {
        logged_in_future(&self.calls)
    }

    fn probe(&self) -> BoxFuture<'_, Result<ProbeAnswer, SourceError>> {
        probe_future(&self.calls, |answer| {
            Ok(narrow_legendary_answer(answer.map_err(|_| SourceError)))
        })
    }

    fn abort(&self) {
        (self.calls.abort)();
    }
}

/// GOG: `gog_probe_session` (`{ verdict, epoch }`, `narrow_gog_answer`), signed in by the config store's `isLoggedIn`.
pub(crate) struct GogSource {
    calls: SourceCalls,
}

impl GogSource {
    pub(crate) fn production() -> GogSource {
        GogSource::with_calls(SourceCalls {
            logged_in: Arc::new(|| {
                let ctx = gog_dispatch::gog_ctx().ok_or(SourceError)?;
                let config = gamelib_gog::stores::store(ctx, gamelib_gog::stores::GogStore::Config)
                    .map_err(|_| SourceError)?;
                Ok(stored_flag_truthy(&config))
            }),
            probe: Arc::new(|| gog_dispatch::rpc_gog_op("gog_probe_session", &[])),
            abort: abort_by_id(abort_id_of(SignInStore::Gog)),
        })
    }

    pub(crate) fn with_calls(calls: SourceCalls) -> GogSource {
        GogSource { calls }
    }
}

impl VerdictSource for GogSource {
    fn store(&self) -> SignInStore {
        SignInStore::Gog
    }

    fn is_logged_in(&self) -> BoxFuture<'_, Result<bool, SourceError>> {
        logged_in_future(&self.calls)
    }

    fn probe(&self) -> BoxFuture<'_, Result<ProbeAnswer, SourceError>> {
        probe_future(&self.calls, |answer| {
            Ok(narrow_gog_answer(answer.map_err(|_| SourceError)))
        })
    }

    fn abort(&self) {
        (self.calls.abort)();
    }
}

/// Amazon: `nile_probe_session` (`{ outcome, epoch }`, Decision B: the answer is applied, no verdict frame), signed in when
/// nile's `current_user.json` holds an account.
pub(crate) struct NileSource {
    calls: SourceCalls,
}

impl NileSource {
    pub(crate) fn production() -> NileSource {
        NileSource::with_calls(SourceCalls {
            logged_in: Arc::new(|| {
                let ctx = nile_dispatch::nile_ctx().ok_or(SourceError)?;
                Ok(gamelib_nile::auth::user::is_logged_in(ctx))
            }),
            probe: Arc::new(|| {
                let ctx = nile_dispatch::nile_ctx().ok_or("nile_probe_session:not-ready")?;
                gamelib_nile::dispatch_sync(
                    "nile_probe_session",
                    &[launch_dispatch::runner_host()],
                    ctx,
                )
            }),
            abort: abort_by_id(abort_id_of(SignInStore::Nile)),
        })
    }

    pub(crate) fn with_calls(calls: SourceCalls) -> NileSource {
        NileSource { calls }
    }
}

/// `nile_probe_session`'s `{ outcome, epoch }` answer, narrowed as GOG's is (the same epoch rules): a rejected call, a
/// non-object or an outcome outside the three is `unknown` with no epoch.
fn narrow_nile_answer(answer: Result<Value, SourceError>) -> ProbeAnswer {
    let renamed = answer.map(|value| match value {
        Value::Object(mut fields) => {
            if let Some(outcome) = fields.remove("outcome") {
                fields.insert("verdict".to_string(), outcome);
            }
            Value::Object(fields)
        }
        other => other,
    });
    narrow_gog_answer(renamed)
}

impl VerdictSource for NileSource {
    fn store(&self) -> SignInStore {
        SignInStore::Nile
    }

    fn is_logged_in(&self) -> BoxFuture<'_, Result<bool, SourceError>> {
        logged_in_future(&self.calls)
    }

    fn probe(&self) -> BoxFuture<'_, Result<ProbeAnswer, SourceError>> {
        probe_future(&self.calls, |answer| {
            Ok(narrow_nile_answer(answer.map_err(|_| SourceError)))
        })
    }

    fn abort(&self) {
        (self.calls.abort)();
    }
}

/// Humble: `humble_sign_in_probe` (`{ outcome, applied }`; Rust applies the verdict itself, so the pass applies none).
pub(crate) struct HumbleSource {
    calls: SourceCalls,
}

impl HumbleSource {
    pub(crate) fn production() -> HumbleSource {
        HumbleSource::with_calls(SourceCalls {
            logged_in: Arc::new(|| bool_answer(humble_dispatch::rpc_humble_is_logged_in(&[]))),
            probe: Arc::new(|| {
                humble_dispatch::rpc_humble_sign_in_probe(&[
                    serde_json::json!({ "trigger": "boot-probe" }),
                ])
            }),
            // Humble runs no abortable child: the probe reads a stored session.
            abort: Arc::new(|| {}),
        })
    }

    pub(crate) fn with_calls(calls: SourceCalls) -> HumbleSource {
        HumbleSource { calls }
    }
}

/// Humble's `{ outcome, applied }` answer, narrowed. Anything else is a failed probe (`unknown`, never a write).
fn narrow_humble_answer(answer: Result<Value, String>) -> Result<ProbeAnswer, SourceError> {
    let Ok(Value::Object(fields)) = answer else {
        return Err(SourceError);
    };
    let outcome = fields
        .get("outcome")
        .and_then(Value::as_str)
        .and_then(word_outcome)
        .ok_or(SourceError)?;
    let applied = fields
        .get("applied")
        .and_then(Value::as_bool)
        .ok_or(SourceError)?;
    Ok(ProbeAnswer::Applied { outcome, applied })
}

impl VerdictSource for HumbleSource {
    fn store(&self) -> SignInStore {
        SignInStore::Humble
    }

    fn is_logged_in(&self) -> BoxFuture<'_, Result<bool, SourceError>> {
        logged_in_future(&self.calls)
    }

    fn probe(&self) -> BoxFuture<'_, Result<ProbeAnswer, SourceError>> {
        probe_future(&self.calls, narrow_humble_answer)
    }

    fn abort(&self) {
        (self.calls.abort)();
    }
}

/// Steam: the credential-presence probe the TypeScript ran (`steamUser.probeCredentialPresence`, which asked
/// `steamsvc_probe_credential`), never opening the CM; signed in by the TypeScript Steam config store's `isLoggedIn`.
pub(crate) struct SteamSource {
    calls: SourceCalls,
}

impl SteamSource {
    pub(crate) fn production() -> SteamSource {
        SteamSource::with_calls(SourceCalls {
            logged_in: Arc::new(|| {
                let config = open_steam_config().ok_or(SourceError)?;
                Ok(stored_flag_truthy(&config))
            }),
            probe: Arc::new(|| steamsvc_dispatch::rpc_steamsvc_probe_credential(&[])),
            // The probe reads a stored credential: no abortable child.
            abort: Arc::new(|| {}),
        })
    }

    pub(crate) fn with_calls(calls: SourceCalls) -> SteamSource {
        SteamSource { calls }
    }
}

/// `steamsvc_probe_credential`'s answer: `healthy` or `expired`, anything else `unknown`. A failed call is an error (`unknown`,
/// never a write).
fn narrow_steam_answer(answer: Result<Value, String>) -> Result<ProbeAnswer, SourceError> {
    let value = answer.map_err(|_| SourceError)?;
    let outcome = match value.as_str().and_then(word_outcome) {
        Some(outcome @ (SignInProbeOutcome::Healthy | SignInProbeOutcome::Expired)) => outcome,
        _ => SignInProbeOutcome::Unknown,
    };
    Ok(ProbeAnswer::Outcome(outcome))
}

impl VerdictSource for SteamSource {
    fn store(&self) -> SignInStore {
        SignInStore::Steam
    }

    fn is_logged_in(&self) -> BoxFuture<'_, Result<bool, SourceError>> {
        logged_in_future(&self.calls)
    }

    fn probe(&self) -> BoxFuture<'_, Result<ProbeAnswer, SourceError>> {
        probe_future(&self.calls, narrow_steam_answer)
    }

    fn abort(&self) {
        (self.calls.abort)();
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The owner
// ---------------------------------------------------------------------------------------------------------------------

/// Whether the frame that was tapped still goes on to the sidecar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Forward {
    Yes,
    No,
}

/// What a sign-in frame said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    SignedIn,
    SignedOut,
    Verdict(SignInProbeOutcome),
}

/// The store a tapped channel belongs to, and whether the frame still goes on to the sidecar (active or not, 92.3 WR-01).
fn tapped(channel: &str) -> Option<(SignInStore, Forward)> {
    match channel {
        "gogSignInChanged" => Some((SignInStore::Gog, Forward::No)),
        "nileSignInChanged" => Some((SignInStore::Nile, Forward::No)),
        "steamSignInChanged" => Some((SignInStore::Steam, Forward::Yes)),
        // 92.3-14: no TypeScript consumer of the Humble frame remains (the view and its seed are gone), so the owner consumes it.
        "humbleSignInChanged" => Some((SignInStore::Humble, Forward::No)),
        _ => None,
    }
}

/// The GOG, Amazon and Steam frame: `{ kind, outcome? }`, strictly. A verdict carries an outcome and no other kind does.
fn parse_change(args: &[Value]) -> Option<Change> {
    let [Value::Object(fields)] = args else {
        return None;
    };
    if fields.keys().any(|key| key != "kind" && key != "outcome") {
        return None;
    }
    let kind = fields.get("kind")?.as_str()?;
    let outcome = match fields.get("outcome") {
        None => None,
        Some(value) => Some(word_outcome(value.as_str()?)?),
    };
    match (kind, outcome) {
        ("signedIn", None) => Some(Change::SignedIn),
        ("signedOut", None) => Some(Change::SignedOut),
        ("verdict", Some(outcome)) => Some(Change::Verdict(outcome)),
        _ => None,
    }
}

/// The Humble frame: `{ isLoggedIn: bool, note: "signedIn" | "signedOut" | null }`, strictly. `Some(None)` is a frame with no
/// note, which applies nothing.
fn parse_humble_note(args: &[Value]) -> Option<Option<Change>> {
    let [Value::Object(fields)] = args else {
        return None;
    };
    if fields.len() != 2 || !fields.get("isLoggedIn")?.is_boolean() {
        return None;
    }
    match fields.get("note")? {
        Value::Null => Some(None),
        Value::String(note) if note == "signedIn" => Some(Some(Change::SignedIn)),
        Value::String(note) if note == "signedOut" => Some(Some(Change::SignedOut)),
        _ => None,
    }
}

/// The shell's sign-in owner: the pass, the epochs, the outcome map and the flag store, one per boot.
pub(crate) struct SignInOwner {
    pass: Pass,
    deps: Arc<PassDeps>,
    epochs: Arc<Epochs>,
    outcomes: Arc<Outcomes>,
    flags: Arc<dyn FlagStore>,
    log: LogSink,
    /// Off until [`activate`]: while it is off the tap changes nothing and no pass starts.
    active: AtomicBool,
    /// The last connectivity status the sidecar's `connectivity-changed` message carried, as "was it online": `None` before the
    /// shell saw one. The first pass starts from it ([`activate`]); an edge after that goes to `Pass::on_connectivity`.
    last_online: Mutex<Option<bool>>,
}

impl SignInOwner {
    /// Builds the owner over `sources`. Starts no pass, spawns nothing and waits on nothing.
    fn new(
        sources: Vec<Arc<dyn VerdictSource>>,
        flags: Arc<dyn FlagStore>,
        emitter: Arc<dyn FrontendEmitter>,
        shutdown: Shutdown,
        log: LogSink,
    ) -> SignInOwner {
        let epochs = Arc::new(Epochs::new());
        let outcomes = Arc::new(Outcomes::new(
            epochs.clone(),
            Arc::new(ShellOutcomesEmitter::new(emitter, log.clone())),
        ));
        let deps = Arc::new(PassDeps::new(
            sources,
            epochs.clone(),
            outcomes.clone(),
            flags.clone(),
            shutdown,
        ));
        SignInOwner {
            pass: Pass::new(),
            deps,
            epochs,
            outcomes,
            flags,
            log,
            active: AtomicBool::new(false),
            last_online: Mutex::new(None),
        }
    }

    /// The five real sources over the real flag store, publishing through the app's frontend emitter.
    fn production(app: &AppHandle) -> SignInOwner {
        let sources: Vec<Arc<dyn VerdictSource>> = vec![
            Arc::new(LegendarySource::production()),
            Arc::new(GogSource::production()),
            Arc::new(NileSource::production()),
            Arc::new(HumbleSource::production()),
            Arc::new(SteamSource::production()),
        ];
        SignInOwner::new(
            sources,
            Arc::new(ShellFlagStore::production()),
            Arc::new(steampoll_dispatch::TauriFrontendEmitter(app.clone())),
            gamelib_core::shutdown::global().clone(),
            Arc::new(shell_log),
        )
    }

    fn is_active(&self) -> bool {
        self.active.load(Ordering::SeqCst)
    }

    /// Switches the owner on and registers the pass (the first pass runs once `online`, one runtime turn later, off the caller's
    /// thread). A second call does nothing. The pass is registered here, not in a spawned task, so a connectivity message that
    /// follows on the caller's thread finds the pass already started and cannot be overwritten by its stale start state.
    fn activate(&self, online: bool) {
        if self.active.swap(true, Ordering::SeqCst) {
            return;
        }
        // `Pass::start` spawns on the current tokio runtime, so enter the shell's own for the call.
        let _runtime = tauri::async_runtime::handle().inner().enter();
        self.pass.start(self.deps.clone(), online, None);
    }

    /// The last status the shell saw, as "was it online" (online when it saw none: the monitor has not spoken yet).
    fn last_online(&self) -> bool {
        self.last_online
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .unwrap_or(true)
    }

    /// A `connectivity-changed` status from the sidecar. It is always remembered; once the owner is on, a non-online to online
    /// edge starts one more pass (`Pass::on_connectivity` owns the edge rule, so online then online starts none). Called on the
    /// sidecar reader thread, in the order the sidecar sent the messages.
    fn on_connectivity(&self, status: &str) {
        *self.last_online.lock().unwrap_or_else(|e| e.into_inner()) = Some(status == "online");
        if !self.is_active() {
            return;
        }
        let _runtime = tauri::async_runtime::handle().inner().enter();
        self.pass.on_connectivity(status);
    }

    /// [`note_sign_in_succeeded`] on this owner: nothing while it is off.
    fn note_sign_in_succeeded(&self, store: SignInStore) {
        if self.is_active() {
            self.outcomes.note_sign_in_succeeded(store);
        }
    }

    /// [`note_signed_out`] on this owner: nothing while it is off.
    fn note_signed_out(&self, store: SignInStore) {
        if self.is_active() {
            self.outcomes.note_signed_out(store);
        }
    }

    /// The tap. The GOG, Amazon and Humble frames are consumed and the Steam frame still goes on (its TypeScript listener drops
    /// the leases on `signedOut`), active or not. Inactive: nothing is recorded (92.3 WR-01: a frame before READY, such as the
    /// boot refresh's Amazon verdict, has no sidecar consumer and nothing to fence; the first pass re-derives the state). Active:
    /// `signedIn` and `signedOut` are noted and a `verdict` is applied with the epoch captured now. A malformed frame is dropped
    /// with one fixed line.
    fn observe(&self, channel: &str, args: &[Value]) -> Forward {
        let Some((store, forward)) = tapped(channel) else {
            return Forward::Yes;
        };
        if !self.is_active() {
            return forward;
        }
        let change = if store == SignInStore::Humble {
            parse_humble_note(args)
        } else {
            parse_change(args).map(Some)
        };
        let Some(change) = change else {
            (self.log)(FRAME_DROPPED_LINE);
            return Forward::No;
        };
        match change {
            Some(Change::SignedIn) => self.outcomes.note_sign_in_succeeded(store),
            Some(Change::SignedOut) => self.outcomes.note_signed_out(store),
            Some(Change::Verdict(outcome)) => {
                self.apply_verdict_frame(store, outcome, self.epochs.capture(store));
            }
            None => {}
        }
        forward
    }

    /// A `verdict` frame: applied behind the epoch fence with the epoch `captured` when the frame arrived. A moved epoch is
    /// stale and changes nothing.
    ///
    /// Amazon's frame is the library refresh's verdict, and this owner is its one writer (92.3 CR-01: the crate sends it and
    /// never touches the flag). As the TS `refreshNile` did, every non-stale Amazon outcome is recorded (inside the fence, as
    /// the pass records) and published, so a healthy sync after a latched `expired` leaves the renderer at `healthy`. GOG's
    /// and Steam's frames keep their listeners' rule: recorded and published only when the flag moved (`latched` or `cleared`).
    fn apply_verdict_frame(&self, store: SignInStore, outcome: SignInProbeOutcome, captured: u64) {
        let Ok(verdict_store) = VerdictStore::try_from(store) else {
            return;
        };
        if store == SignInStore::Nile {
            let result = apply_verdict_then(
                verdict_store,
                outcome,
                captured,
                &self.epochs,
                self.flags.as_ref(),
                || self.outcomes.record(store, Some(outcome)),
            );
            if result != SignInVerdict::Stale {
                self.outcomes.publish();
            }
            return;
        }
        let result = apply_verdict(
            verdict_store,
            outcome,
            captured,
            &self.epochs,
            self.flags.as_ref(),
        );
        if matches!(result, SignInVerdict::Latched | SignInVerdict::Cleared) {
            self.outcomes.record(store, Some(outcome));
            self.outcomes.publish();
        }
    }
}

/// Builds the one owner and stores it. Called from `run_setup` after the sideload context. Starts no pass, spawns nothing and
/// waits on nothing; a second call keeps the first owner.
pub(crate) fn install(app: &AppHandle) {
    drop(SIGNIN.set(Arc::new(SignInOwner::production(app))));
}

/// Switches the owner on: the tap starts acting and the pass starts with the last connectivity status the shell saw (online when
/// it saw none). Called from the one place, the sidecar's READY line (`sidecar.rs`), in the same commit that retired the
/// TypeScript owner, so two owners never probe or write flags at once. A second READY switches nothing on again.
pub(crate) fn activate() {
    let Some(owner) = SIGNIN.get() else {
        return;
    };
    owner.activate(owner.last_online());
}

/// Hands the owner a status change from the shell's connectivity owner (`connectivity_native.rs`, once per change; before Phase 98 plan 09
/// it was the sidecar's `connectivity-changed` message, sniffed in `sidecar.rs`). A non-online to online edge, once the owner is on, runs one more pass.
pub(crate) fn observe_connectivity(status: &str) {
    if let Some(owner) = SIGNIN.get() {
        owner.on_connectivity(status);
    }
}

/// The tap `engine_dispatch::send_frame_to_sidecar` calls before it forwards a frame. Answers whether the frame still goes to the
/// sidecar. With no owner yet, as with an inactive one, nothing is recorded and the GOG, Amazon and Humble frames are consumed all
/// the same (the sidecar has no consumer for them); every other frame goes on.
pub(crate) fn observe_frame(channel: &str, args: &[Value]) -> Forward {
    match SIGNIN.get() {
        Some(owner) => owner.observe(channel, args),
        None => tapped(channel).map_or(Forward::Yes, |(_, forward)| forward),
    }
}

/// A sign-in the shell ran itself completed (Epic's native `login`, 92.3-15, D-25): the store's epoch moves and its outcome is
/// `healthy`, published once. Does nothing without an owner or while the owner is off, as the tap does.
pub(crate) fn note_sign_in_succeeded(store: SignInStore) {
    if let Some(owner) = SIGNIN.get() {
        owner.note_sign_in_succeeded(store);
    }
}

/// A sign-out the shell ran itself finished (Epic's native `logoutLegendary`, 92.3-15, D-25): the store's epoch moves and its
/// outcome is dropped, published once. Does nothing without an owner or while the owner is off.
pub(crate) fn note_signed_out(store: SignInStore) {
    if let Some(owner) = SIGNIN.get() {
        owner.note_signed_out(store);
    }
}

/// The current outcome map (what `getSignInProbeOutcomes` answers): empty before the owner exists and before a pass or a note
/// records anything.
pub(crate) fn outcomes_snapshot() -> std::collections::BTreeMap<SignInStore, SignInProbeOutcome> {
    SIGNIN
        .get()
        .map(|owner| owner.outcomes.snapshot())
        .unwrap_or_default()
}

/// The line logged, once per boot, the first time `getSignInProbeOutcomes` answers on the native path (D-53). Fixed text: the
/// channel name and nothing the answer holds.
const GET_SIGN_IN_PROBE_OUTCOMES_NOTE: &str = "getSignInProbeOutcomes answered on the native path";

/// Whether `getSignInProbeOutcomes` has logged its note in this process.
static GET_SIGN_IN_PROBE_OUTCOMES_NOTED: AtomicBool = AtomicBool::new(false);

/// The body of the native `getSignInProbeOutcomes` handler over a given map, once-flag and note: a pure getter that takes no
/// argument and starts no probe (P3, T-49-11), answering the `SignInProbeOutcomeMap` the renderer reads (`{ [store]: outcome }`,
/// stores with no outcome absent). Labels only (T-92.3-42).
fn outcomes_answer(
    snapshot: std::collections::BTreeMap<SignInStore, SignInProbeOutcome>,
    noted: &AtomicBool,
    note: impl FnOnce(),
    args: &[Value],
) -> Result<Value, String> {
    if !args.is_empty() {
        return Err(native_router::invalid_args(
            "getSignInProbeOutcomes",
            &["(args)"],
            &["too_big"],
        ));
    }
    let answer =
        serde_json::to_value(snapshot).map_err(|_| "sign-in-outcomes:not-ready".to_string())?;
    if !noted.swap(true, Ordering::SeqCst) {
        note();
    }
    Ok(answer)
}

/// The native `getSignInProbeOutcomes` handler (slice `signin`, 92.3-14): the owner's outcome map, for a renderer that mounted
/// after the `signInProbeOutcomes` push.
pub(crate) fn get_sign_in_probe_outcomes(
    _ctx: Arc<native_router::NativeCtx>,
    args: Vec<Value>,
) -> native_router::NativeFuture {
    Box::pin(async move {
        outcomes_answer(
            outcomes_snapshot(),
            &GET_SIGN_IN_PROBE_OUTCOMES_NOTED,
            || shell_log(GET_SIGN_IN_PROBE_OUTCOMES_NOTE),
            &args,
        )
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use gamelib_signin::run_pass;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::sync::Mutex;
    use std::time::Duration;

    /// A recorder for emitted frames.
    #[derive(Default)]
    struct Recording(Mutex<Vec<(String, Vec<Value>)>>);

    impl FrontendEmitter for Recording {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0.lock().unwrap().push((channel.to_string(), args));
        }
    }

    /// A recorder for log lines.
    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl Lines {
        fn sink(self: &Arc<Self>) -> LogSink {
            let lines = self.clone();
            Arc::new(move |line| lines.0.lock().unwrap().push(line.to_string()))
        }

        fn all(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    /// Opens each verdict store's config over `home`, the way the contexts do (one file per store), through one store host.
    fn temp_open(home: &FakeHome) -> StoreOpen {
        let host = Arc::new(StoreHost::new());
        let root = home.root().to_path_buf();
        Arc::new(move |store| {
            let (key, dir) = match store {
                VerdictStore::Legendary => ("legendary_store/config", "legendary_store"),
                VerdictStore::Gog => ("gog_store/config", "gog_store"),
                VerdictStore::Nile => ("nile_store/config", "nile_store"),
                VerdictStore::Steam => ("steam_store/config", "steam_store"),
            };
            let row = gamelib_store::table::row_for_key(key)?;
            host.open_row(row, root.join(dir).join("config.json")).ok()
        })
    }

    /// The frames a recording sink was sent, each its channel and its arguments.
    type SentFrames = Arc<Mutex<Vec<(String, Vec<Value>)>>>;

    fn recording_frames() -> (FrameSink, SentFrames) {
        let sent: SentFrames = Arc::default();
        let sink = sent.clone();
        (
            Arc::new(move |channel, args| {
                sink.lock().unwrap().push((channel.to_string(), args));
            }),
            sent,
        )
    }

    fn stub_calls(
        logged_in: bool,
        probe: Result<Value, String>,
        aborts: Arc<Mutex<u32>>,
    ) -> SourceCalls {
        SourceCalls {
            logged_in: Arc::new(move || Ok(logged_in)),
            probe: Arc::new(move || probe.clone()),
            abort: Arc::new(move || *aborts.lock().unwrap() += 1),
        }
    }

    /// An owner over `sources` and the flag store opened over `home`, with a recording emitter and log.
    fn owner_over(
        sources: Vec<Arc<dyn VerdictSource>>,
        home: &FakeHome,
    ) -> (
        SignInOwner,
        Arc<Recording>,
        Arc<Lines>,
        SentFrames,
        Shutdown,
    ) {
        let emitter = Arc::new(Recording::default());
        let lines = Arc::new(Lines::default());
        let (frames, sent) = recording_frames();
        let shutdown = Shutdown::new();
        let owner = SignInOwner::new(
            sources,
            Arc::new(ShellFlagStore::new(temp_open(home), frames)),
            emitter.clone(),
            shutdown.clone(),
            lines.sink(),
        );
        (owner, emitter, lines, sent, shutdown)
    }

    fn legendary_stub(probe: Value) -> Arc<dyn VerdictSource> {
        Arc::new(LegendarySource::with_calls(stub_calls(
            true,
            Ok(probe),
            Arc::default(),
        )))
    }

    fn read_flag(home: &FakeHome, store: VerdictStore) -> Option<bool> {
        ShellFlagStore::new(temp_open(home), recording_frames().0).expired(store)
    }

    // ----- Task 1: the tracer ---------------------------------------------------------------------------------------

    /// `install` builds the owner and starts no pass: the map is empty, `request` answers false and the owner is off.
    #[test]
    fn signin_dispatch_a_built_owner_starts_no_pass_and_is_inactive() {
        let home = FakeHome::new("signin-shell-built-");
        let (owner, emitter, _, _, shutdown) =
            owner_over(vec![legendary_stub(json!("expired"))], &home);
        assert!(!owner.is_active());
        assert!(owner.outcomes.snapshot().is_empty());
        assert!(!owner.pass.request(), "no pass before start");
        assert!(emitter.0.lock().unwrap().is_empty());
        assert!(
            shutdown.drain(Duration::ZERO).is_empty(),
            "nothing registered"
        );
        // The production owner is not built before `install`, and the module-level view says the same.
        assert!(outcomes_snapshot().is_empty());
    }

    /// The tracer: one pass over the real Epic source and the real flag store. `expired` latches `expired: true` in the temp
    /// legendary config store and records `legendary:expired`; a `healthy` answer then deletes the key (never stores false).
    #[tokio::test]
    async fn signin_dispatch_a_pass_over_the_epic_source_latches_and_then_clears_the_flag() {
        let home = FakeHome::new("signin-shell-tracer-");
        let (owner, emitter, lines, _, _) =
            owner_over(vec![legendary_stub(json!("expired"))], &home);
        let labels = run_pass(&owner.deps).await;
        assert_eq!(labels, vec!["legendary:expired".to_string()]);
        assert_eq!(read_flag(&home, VerdictStore::Legendary), Some(true));
        assert_eq!(
            owner.outcomes.snapshot().get(&SignInStore::Legendary),
            Some(&SignInProbeOutcome::Expired)
        );
        // One publish, on the TypeScript's channel and in its shape.
        let pushed = emitter.0.lock().unwrap().clone();
        assert_eq!(
            pushed,
            vec![(
                "signInProbeOutcomes".to_string(),
                vec![json!({ "outcomes": { "legendary": "expired" } })]
            )]
        );
        assert_eq!(
            lines.all(),
            vec!["sign-in outcomes: legendary:expired".to_string()]
        );

        // The same store, now answering healthy: the flag is deleted.
        let (healthy, _, _, _, _) = owner_over(vec![legendary_stub(json!("healthy"))], &home);
        let labels = run_pass(&healthy.deps).await;
        assert_eq!(labels, vec!["legendary:healthy".to_string()]);
        assert_eq!(read_flag(&home, VerdictStore::Legendary), None);
        let on_disk =
            std::fs::read_to_string(home.root().join("legendary_store").join("config.json"))
                .unwrap();
        assert!(
            !on_disk.contains("expired"),
            "the key is deleted, never stored false: {on_disk}"
        );
    }

    // ----- Task 2: the sources, the Steam flag, the pass's registrant ------------------------------------------------

    /// GOG and Amazon answer `WithEpoch`; a malformed answer is `unknown` with no epoch.
    #[test]
    fn signin_dispatch_gog_and_nile_answers_carry_their_epoch() {
        let with = |outcome, epoch| ProbeAnswer::WithEpoch { outcome, epoch };
        assert_eq!(
            narrow_gog_answer(Ok(json!({ "verdict": "expired", "epoch": 4 }))),
            with(SignInProbeOutcome::Expired, Some(4))
        );
        assert_eq!(
            narrow_nile_answer(Ok(json!({ "outcome": "healthy", "epoch": 7 }))),
            with(SignInProbeOutcome::Healthy, Some(7))
        );
        assert_eq!(
            narrow_nile_answer(Ok(json!({ "outcome": "healthy", "epoch": -1 }))),
            with(SignInProbeOutcome::Healthy, None),
            "a bad epoch is dropped and the outcome kept"
        );
        for bad in [
            Ok(json!({ "outcome": "stale", "epoch": 1 })),
            Ok(json!({ "epoch": 1 })),
            Ok(json!("healthy")),
            Err(SourceError),
        ] {
            assert_eq!(
                narrow_nile_answer(bad),
                with(SignInProbeOutcome::Unknown, None)
            );
        }
    }

    /// Humble answers `Applied`, Steam `Outcome`.
    #[test]
    fn signin_dispatch_humble_answers_applied_and_steam_answers_the_outcome() {
        assert_eq!(
            narrow_humble_answer(Ok(json!({ "outcome": "expired", "applied": false }))),
            Ok(ProbeAnswer::Applied {
                outcome: SignInProbeOutcome::Expired,
                applied: false
            })
        );
        for bad in [
            Ok(json!({ "outcome": "expired" })),
            Ok(json!({ "outcome": "odd", "applied": true })),
            Ok(json!(true)),
            Err("humble_sign_in_probe:not-ready".to_string()),
        ] {
            assert_eq!(narrow_humble_answer(bad), Err(SourceError));
        }
        assert_eq!(
            narrow_steam_answer(Ok(json!("expired"))),
            Ok(ProbeAnswer::Outcome(SignInProbeOutcome::Expired))
        );
        assert_eq!(
            narrow_steam_answer(Ok(json!("stale"))),
            Ok(ProbeAnswer::Outcome(SignInProbeOutcome::Unknown))
        );
        assert_eq!(
            narrow_steam_answer(Err("steamsvc:not-ready".to_string())),
            Err(SourceError)
        );
    }

    /// Every source answers through its own calls on a thread of its own, over the real narrowing.
    #[tokio::test]
    async fn signin_dispatch_each_source_answers_its_store_shape_through_its_calls() {
        let calls = |probe: Value| stub_calls(true, Ok(probe), Arc::default());
        let gog = GogSource::with_calls(calls(json!({ "verdict": "healthy", "epoch": 2 })));
        assert_eq!(gog.store(), SignInStore::Gog);
        assert_eq!(gog.is_logged_in().await, Ok(true));
        assert_eq!(
            gog.probe().await,
            Ok(ProbeAnswer::WithEpoch {
                outcome: SignInProbeOutcome::Healthy,
                epoch: Some(2)
            })
        );
        let nile = NileSource::with_calls(calls(json!({ "outcome": "expired", "epoch": 3 })));
        assert_eq!(nile.store(), SignInStore::Nile);
        assert_eq!(
            nile.probe().await,
            Ok(ProbeAnswer::WithEpoch {
                outcome: SignInProbeOutcome::Expired,
                epoch: Some(3)
            })
        );
        let humble =
            HumbleSource::with_calls(calls(json!({ "outcome": "healthy", "applied": true })));
        assert_eq!(humble.store(), SignInStore::Humble);
        assert_eq!(
            humble.probe().await,
            Ok(ProbeAnswer::Applied {
                outcome: SignInProbeOutcome::Healthy,
                applied: true
            })
        );
        let steam = SteamSource::with_calls(calls(json!("healthy")));
        assert_eq!(steam.store(), SignInStore::Steam);
        assert_eq!(
            steam.probe().await,
            Ok(ProbeAnswer::Outcome(SignInProbeOutcome::Healthy))
        );
        // A failed signed-in read counts as an error, never as a signed-in answer.
        let failed = LegendarySource::with_calls(SourceCalls {
            logged_in: Arc::new(|| Err(SourceError)),
            probe: Arc::new(|| Ok(Value::Null)),
            abort: Arc::new(|| {}),
        });
        assert_eq!(failed.is_logged_in().await, Err(SourceError));
        assert_eq!(bool_answer(Ok(json!("yes"))), Err(SourceError));
        assert_eq!(bool_answer(Ok(json!(true))), Ok(true));
    }

    /// The Steam flag write sends exactly one `steamCredentialsMissingChanged` frame and touches no file; the read is the
    /// TypeScript store's own `credentialsMissing`.
    #[test]
    fn signin_dispatch_the_steam_flag_write_is_one_frame_and_no_file() {
        let home = FakeHome::new("signin-shell-steam-flag-");
        let (frames, sent) = recording_frames();
        let flags = ShellFlagStore::new(temp_open(&home), frames);
        flags.set_expired(VerdictStore::Steam, true);
        flags.set_expired(VerdictStore::Steam, false);
        assert_eq!(
            sent.lock().unwrap().clone(),
            vec![
                (
                    "steamCredentialsMissingChanged".to_string(),
                    vec![json!({ "credentialsMissing": true })]
                ),
                (
                    "steamCredentialsMissingChanged".to_string(),
                    vec![json!({ "credentialsMissing": false })]
                ),
            ]
        );
        assert!(
            !home.root().join("steam_store").exists(),
            "the owner opened and wrote no Steam file"
        );

        // The read comes from the TypeScript store: a stored `credentialsMissing: true` is set, anything else is not.
        let open = temp_open(&home);
        open(VerdictStore::Steam)
            .unwrap()
            .set("credentialsMissing", Json::Bool(true))
            .unwrap();
        assert_eq!(flags.expired(VerdictStore::Steam), Some(true));
    }

    /// 98.3-14: every file the TypeScript flag listener left (`steam_credentials_flag`, recorded from it before it was deleted)
    /// is what the flag store leaves over the same seed: `true` sets the key, `false` removes it, every other key stays.
    #[test]
    fn signin_dispatch_the_steam_flag_write_replays_every_recorded_file() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-signin/tests/fixtures/golden/steam_credentials_flag");
        let read = |path: &std::path::Path| -> Value {
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        let manifest = read(&dir.join("MANIFEST.json"));
        let mut compared = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|name| name == "MANIFEST.json") {
                continue;
            }
            let case = read(&path);
            let home = FakeHome::new("signin-shell-steam-flag-");
            let file = home.root().join("steam_store/config.json");
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, serde_json::to_string(&case["seed"]).unwrap()).unwrap();
            let flags = ShellFlagStore::new(temp_open(&home), recording_frames().0);
            flags.set_expired(
                VerdictStore::Steam,
                case["credentialsMissing"].as_bool().unwrap(),
            );
            assert_eq!(read(&file), case["config"], "{}", path.display());
            compared += 1;
        }
        assert_eq!(compared, manifest["count"].as_u64().unwrap());
        assert!(compared >= 4, "below the floor: {compared}");
    }

    /// GOG's and Amazon's flags live in their own config stores and latch and clear independently.
    #[test]
    fn signin_dispatch_the_flag_store_latches_and_clears_each_store_on_its_own() {
        let home = FakeHome::new("signin-shell-flags-");
        let flags = ShellFlagStore::new(temp_open(&home), recording_frames().0);
        assert_eq!(flags.expired(VerdictStore::Gog), None);
        flags.set_expired(VerdictStore::Gog, true);
        flags.set_expired(VerdictStore::Nile, true);
        assert_eq!(flags.expired(VerdictStore::Gog), Some(true));
        assert_eq!(flags.expired(VerdictStore::Nile), Some(true));
        assert_eq!(flags.expired(VerdictStore::Legendary), None);
        flags.set_expired(VerdictStore::Gog, false);
        assert_eq!(flags.expired(VerdictStore::Gog), None);
        assert_eq!(flags.expired(VerdictStore::Nile), Some(true));
    }

    /// A source that never answers: `abort` is counted, `probe` is released by a gate the test holds.
    struct Hung {
        store: SignInStore,
        aborts: Arc<Mutex<u32>>,
    }

    impl VerdictSource for Hung {
        fn store(&self) -> SignInStore {
            self.store
        }
        fn is_logged_in(&self) -> BoxFuture<'_, Result<bool, SourceError>> {
            Box::pin(async { Ok(true) })
        }
        fn probe(&self) -> BoxFuture<'_, Result<ProbeAnswer, SourceError>> {
            Box::pin(std::future::pending())
        }
        fn abort(&self) {
            *self.aborts.lock().unwrap() += 1;
        }
    }

    /// A source that does not answer within 45 s is aborted once and records `unknown` (which writes nothing).
    #[tokio::test(start_paused = true)]
    async fn signin_dispatch_a_probe_past_the_bound_is_aborted_once() {
        let home = FakeHome::new("signin-shell-bound-");
        let aborts = Arc::new(Mutex::new(0));
        let hung: Arc<dyn VerdictSource> = Arc::new(Hung {
            store: SignInStore::Nile,
            aborts: aborts.clone(),
        });
        let (owner, _, _, _, _) = owner_over(vec![hung], &home);
        let labels = run_pass(&owner.deps).await;
        assert_eq!(labels, vec!["nile:unknown".to_string()]);
        assert_eq!(*aborts.lock().unwrap(), 1);
        assert_eq!(read_flag(&home, VerdictStore::Nile), None);
    }

    /// A pass holds one shutdown Registrant while it runs and none after; the token ends a running pass and aborts its source.
    #[tokio::test]
    async fn signin_dispatch_a_running_pass_holds_one_registrant_and_ends_on_the_token() {
        let home = FakeHome::new("signin-shell-registrant-");
        let aborts = Arc::new(Mutex::new(0));
        let hung: Arc<dyn VerdictSource> = Arc::new(Hung {
            store: SignInStore::Legendary,
            aborts: aborts.clone(),
        });
        let (owner, _, _, _, shutdown) = owner_over(vec![hung], &home);
        let observer = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            // Cancels the token and reports who still holds a registrant at the (short) deadline.
            shutdown.drain(Duration::from_millis(1))
        };
        let (labels, held) = tokio::join!(run_pass(&owner.deps), observer);
        assert!(labels.is_empty(), "the token ended the pass: {labels:?}");
        assert_eq!(held, vec!["signin-probe-pass"]);
        assert_eq!(
            *aborts.lock().unwrap(),
            1,
            "the in-flight source was aborted"
        );
        assert!(
            shutdown.drain(Duration::ZERO).is_empty(),
            "no registrant after the pass"
        );
    }

    // ----- Task 3: the tap -------------------------------------------------------------------------------------------

    fn tap_owner(home: &FakeHome) -> (SignInOwner, Arc<Recording>, Arc<Lines>) {
        let (owner, emitter, lines, _, _) =
            owner_over(vec![legendary_stub(json!("healthy"))], home);
        (owner, emitter, lines)
    }

    /// An owner switched on without a pass (92.3-15): the proof seam for a test that drives a real Rust op into the tap, as
    /// `engine_dispatch::send_frame_to_sidecar` does, and reads what `getSignInProbeOutcomes` answers.
    pub(crate) struct ActiveTap {
        owner: SignInOwner,
    }

    impl ActiveTap {
        pub(crate) fn over(home: &FakeHome) -> Self {
            let (owner, _, _) = tap_owner(home);
            owner.active.store(true, Ordering::SeqCst);
            Self { owner }
        }

        /// [`ActiveTap::over`], with Amazon's flag opened by `nile` the way production opens it (`open_flag_store`: the nile
        /// context's own config store, the one document the crate writes too). `nile` is filled once the context exists, since
        /// the context's UI holds this tap.
        pub(crate) fn over_nile(
            home: &FakeHome,
            nile: Arc<std::sync::OnceLock<Arc<gamelib_nile::ctx::NileCtx>>>,
        ) -> Self {
            let others = temp_open(home);
            let open: StoreOpen = Arc::new(move |store| match store {
                VerdictStore::Nile => gamelib_nile::library::stores::config_store(nile.get()?).ok(),
                other => others(other),
            });
            let owner = SignInOwner::new(
                vec![legendary_stub(json!("healthy"))],
                Arc::new(ShellFlagStore::new(open, recording_frames().0)),
                Arc::new(Recording::default()),
                Shutdown::new(),
                Arc::new(Lines::default()).sink(),
            );
            owner.active.store(true, Ordering::SeqCst);
            Self { owner }
        }

        /// One frame through the tap: `Yes` when it would go on to the sidecar, `No` when the owner consumed it.
        pub(crate) fn observe(&self, channel: &str, args: &[Value]) -> Forward {
            self.owner.observe(channel, args)
        }

        /// The persisted flag of `store`, read through the owner's own flag store (the one its verdicts write).
        pub(crate) fn flag(&self, store: VerdictStore) -> Option<bool> {
            self.owner.flags.expired(store)
        }

        /// What the native `getSignInProbeOutcomes` answers over this owner's map.
        pub(crate) fn outcomes_answer(&self) -> Result<Value, String> {
            outcomes_answer(
                self.owner.outcomes.snapshot(),
                &AtomicBool::new(false),
                || {},
                &[],
            )
        }
    }

    const CHANNELS: [&str; 4] = [
        "gogSignInChanged",
        "nileSignInChanged",
        "steamSignInChanged",
        "humbleSignInChanged",
    ];

    /// Inactive (before READY): nothing is recorded or logged, malformed frames included. 92.3 WR-01: the GOG, Amazon and Humble
    /// frames are consumed all the same, because the sidecar has no schema or listener for them (a forwarded one was refused as
    /// `no_schema`); only the Steam frame and non-sign-in frames go on. An early Amazon verdict (the boot refresh can finish before
    /// READY) touches no flag and no outcome.
    #[test]
    fn signin_dispatch_an_inactive_tap_consumes_gog_nile_and_humble_and_records_nothing() {
        let home = FakeHome::new("signin-shell-inactive-");
        let (owner, emitter, lines) = tap_owner(&home);
        for channel in CHANNELS {
            let want = if channel == "steamSignInChanged" {
                Forward::Yes
            } else {
                Forward::No
            };
            assert_eq!(
                owner.observe(channel, &[json!({ "kind": "signedIn" })]),
                want,
                "{channel}"
            );
            assert_eq!(owner.observe(channel, &[json!("junk")]), want, "{channel}");
        }
        let verdict = json!({ "kind": "verdict", "outcome": "expired" });
        assert_eq!(owner.observe("nileSignInChanged", &[verdict]), Forward::No);
        assert_eq!(owner.flags.expired(VerdictStore::Nile), None);
        assert_eq!(owner.observe("showDialog", &[]), Forward::Yes);
        assert!(owner.outcomes.snapshot().is_empty());
        assert!(emitter.0.lock().unwrap().is_empty());
        assert!(lines.all().is_empty());
        // No owner at all (the module-level tap before `install`) consumes the same three and forwards the rest.
        assert_eq!(observe_frame("gogSignInChanged", &[]), Forward::No);
        assert_eq!(observe_frame("nileSignInChanged", &[]), Forward::No);
        assert_eq!(observe_frame("humbleSignInChanged", &[]), Forward::No);
        assert_eq!(observe_frame("steamSignInChanged", &[]), Forward::Yes);
        assert_eq!(observe_frame("showDialog", &[]), Forward::Yes);
    }

    /// 92.3-15 (D-25, Decision E): Epic's native `login` and `logoutLegendary` note the owner in process, because legendary's own frames
    /// carry no outcome. Inactive, a note changes nothing; active, a sign-in is `healthy` and moves the epoch, a sign-out drops the entry
    /// and moves it, and the outcome map is published each time.
    #[test]
    fn signin_dispatch_epic_notes_are_ignored_while_off_and_recorded_once_on() {
        let home = FakeHome::new("signin-shell-epic-notes-");
        let (owner, emitter, _) = tap_owner(&home);
        owner.note_sign_in_succeeded(SignInStore::Legendary);
        owner.note_signed_out(SignInStore::Legendary);
        assert!(owner.outcomes.snapshot().is_empty());
        assert_eq!(owner.epochs.capture(SignInStore::Legendary), 0);
        assert!(emitter.0.lock().unwrap().is_empty());

        owner.active.store(true, Ordering::SeqCst);
        owner.note_sign_in_succeeded(SignInStore::Legendary);
        assert_eq!(
            owner.outcomes.snapshot().get(&SignInStore::Legendary),
            Some(&SignInProbeOutcome::Healthy)
        );
        assert_eq!(owner.epochs.capture(SignInStore::Legendary), 1);
        assert_eq!(emitter.0.lock().unwrap().len(), 1, "one publish per note");

        owner.note_signed_out(SignInStore::Legendary);
        assert_eq!(owner.outcomes.snapshot().get(&SignInStore::Legendary), None);
        assert_eq!(owner.epochs.capture(SignInStore::Legendary), 2);
        assert_eq!(emitter.0.lock().unwrap().len(), 2);
        // Another store is untouched.
        assert_eq!(owner.epochs.capture(SignInStore::Nile), 0);
        // With no owner installed (the unit-test process never installs one) the module-level notes are no-ops.
        note_sign_in_succeeded(SignInStore::Legendary);
        note_signed_out(SignInStore::Legendary);
    }

    /// Active: GOG, Amazon and Humble frames are noted and consumed; the Steam frame is noted and forwarded (its lease drop).
    #[test]
    fn signin_dispatch_an_active_tap_notes_signed_in_and_out_and_consumes_gog_nile_and_humble() {
        let home = FakeHome::new("signin-shell-notes-");
        let (owner, emitter, _) = tap_owner(&home);
        owner.active.store(true, Ordering::SeqCst);

        assert_eq!(
            owner.observe("gogSignInChanged", &[json!({ "kind": "signedIn" })]),
            Forward::No
        );
        assert_eq!(
            owner.outcomes.snapshot().get(&SignInStore::Gog),
            Some(&SignInProbeOutcome::Healthy)
        );
        assert_eq!(owner.epochs.capture(SignInStore::Gog), 1);

        assert_eq!(
            owner.observe("nileSignInChanged", &[json!({ "kind": "signedIn" })]),
            Forward::No
        );
        assert_eq!(
            owner.observe("nileSignInChanged", &[json!({ "kind": "signedOut" })]),
            Forward::No
        );
        assert_eq!(owner.outcomes.snapshot().get(&SignInStore::Nile), None);
        assert_eq!(owner.epochs.capture(SignInStore::Nile), 2);

        assert_eq!(
            owner.observe("steamSignInChanged", &[json!({ "kind": "signedIn" })]),
            Forward::Yes
        );
        assert_eq!(
            owner.observe(
                "humbleSignInChanged",
                &[json!({ "isLoggedIn": true, "note": "signedIn" })]
            ),
            Forward::No
        );
        let map = owner.outcomes.snapshot();
        assert_eq!(
            map.get(&SignInStore::Steam),
            Some(&SignInProbeOutcome::Healthy)
        );
        assert_eq!(
            map.get(&SignInStore::Humble),
            Some(&SignInProbeOutcome::Healthy)
        );
        // A Humble frame with no note applies nothing, and is consumed all the same.
        let before = emitter.0.lock().unwrap().len();
        assert_eq!(
            owner.observe(
                "humbleSignInChanged",
                &[json!({ "isLoggedIn": false, "note": null })]
            ),
            Forward::No
        );
        assert_eq!(emitter.0.lock().unwrap().len(), before);
    }

    /// Active: a `verdict` frame applies behind the fence. It carries the library refresh's Amazon verdict (92.3-02 left that
    /// frame in the crate), and a verdict for a moved epoch is stale and changes nothing.
    #[test]
    fn signin_dispatch_an_active_tap_applies_a_verdict_and_a_stale_one_changes_nothing() {
        let home = FakeHome::new("signin-shell-verdict-");
        let (owner, _, _) = tap_owner(&home);
        owner.active.store(true, Ordering::SeqCst);
        // The owner's own flag store: a second one over the same files would hold its own cached view.
        let flags = owner.flags.clone();

        // The refresh-side Amazon verdict: expired latches the flag, records and publishes; healthy clears it.
        let expired = json!({ "kind": "verdict", "outcome": "expired" });
        assert_eq!(owner.observe("nileSignInChanged", &[expired]), Forward::No);
        assert_eq!(flags.expired(VerdictStore::Nile), Some(true));
        assert_eq!(
            owner.outcomes.snapshot().get(&SignInStore::Nile),
            Some(&SignInProbeOutcome::Expired)
        );
        let healthy = json!({ "kind": "verdict", "outcome": "healthy" });
        assert_eq!(owner.observe("nileSignInChanged", &[healthy]), Forward::No);
        assert_eq!(flags.expired(VerdictStore::Nile), None);

        // A GOG verdict captured before a sign-in landed is stale: no flag, no outcome.
        let captured = owner.epochs.capture(SignInStore::Gog);
        owner.outcomes.note_sign_in_succeeded(SignInStore::Gog);
        owner.apply_verdict_frame(SignInStore::Gog, SignInProbeOutcome::Expired, captured);
        assert_eq!(flags.expired(VerdictStore::Gog), None);
        assert_eq!(
            owner.outcomes.snapshot().get(&SignInStore::Gog),
            Some(&SignInProbeOutcome::Healthy)
        );

        // An unchanged GOG verdict (unknown never writes) records nothing and is still consumed.
        let before = owner.outcomes.snapshot();
        let unknown = json!({ "kind": "verdict", "outcome": "unknown" });
        assert_eq!(owner.observe("gogSignInChanged", &[unknown]), Forward::No);
        assert_eq!(owner.outcomes.snapshot(), before);
    }

    /// 92.3 CR-01: the owner is the one writer of Amazon's refresh verdict, and records every non-stale Amazon outcome as the
    /// TS `refreshNile` did. From a latched `expired` (published as such), a `healthy` frame clears the flag and the renderer is
    /// told `healthy`; with the flag already gone before the frame (what the crate's second write did) the outcome still moves;
    /// an `unknown` frame is recorded without touching the flag; a stale one changes nothing.
    #[test]
    fn signin_dispatch_a_healthy_refresh_after_an_expired_latch_publishes_healthy() {
        let home = FakeHome::new("signin-shell-nile-verdict-");
        let (owner, emitter, _) = tap_owner(&home);
        owner.active.store(true, Ordering::SeqCst);
        let flags = owner.flags.clone();
        let last_published = || emitter.0.lock().unwrap().last().cloned();
        let frame = |outcome: &str| json!({ "kind": "verdict", "outcome": outcome });

        assert_eq!(
            owner.observe("nileSignInChanged", &[frame("expired")]),
            Forward::No
        );
        assert_eq!(flags.expired(VerdictStore::Nile), Some(true));
        assert_eq!(
            last_published(),
            Some((
                "signInProbeOutcomes".to_string(),
                vec![json!({ "outcomes": { "nile": "expired" } })]
            ))
        );

        assert_eq!(
            owner.observe("nileSignInChanged", &[frame("healthy")]),
            Forward::No
        );
        assert_eq!(
            flags.expired(VerdictStore::Nile),
            None,
            "the owner cleared it"
        );
        assert_eq!(
            last_published(),
            Some((
                "signInProbeOutcomes".to_string(),
                vec![json!({ "outcomes": { "nile": "healthy" } })]
            ))
        );

        // The flag already cleared by someone else before the healthy frame: the outcome still moves off `expired`.
        owner.observe("nileSignInChanged", &[frame("expired")]);
        flags.set_expired(VerdictStore::Nile, false);
        owner.observe("nileSignInChanged", &[frame("healthy")]);
        assert_eq!(
            owner.outcomes.snapshot().get(&SignInStore::Nile),
            Some(&SignInProbeOutcome::Healthy)
        );

        // `unknown` is recorded and published, and never writes the flag.
        owner.observe("nileSignInChanged", &[frame("expired")]);
        let published = emitter.0.lock().unwrap().len();
        owner.observe("nileSignInChanged", &[frame("unknown")]);
        assert_eq!(flags.expired(VerdictStore::Nile), Some(true));
        assert_eq!(
            owner.outcomes.snapshot().get(&SignInStore::Nile),
            Some(&SignInProbeOutcome::Unknown)
        );
        assert_eq!(emitter.0.lock().unwrap().len(), published + 1);

        // A stale Amazon verdict: no flag write, no record, no publish.
        let captured = owner.epochs.capture(SignInStore::Nile);
        owner.outcomes.note_signed_out(SignInStore::Nile);
        let published = emitter.0.lock().unwrap().len();
        owner.apply_verdict_frame(SignInStore::Nile, SignInProbeOutcome::Healthy, captured);
        assert_eq!(flags.expired(VerdictStore::Nile), Some(true));
        assert_eq!(owner.outcomes.snapshot().get(&SignInStore::Nile), None);
        assert_eq!(emitter.0.lock().unwrap().len(), published);
    }

    /// Active: a Steam verdict latches by the one-way frame, not a file, and the Steam frame still goes on.
    #[test]
    fn signin_dispatch_an_active_steam_verdict_goes_out_as_the_flag_frame() {
        let home = FakeHome::new("signin-shell-steam-verdict-");
        let (owner, _, _, sent, _) = owner_over(vec![legendary_stub(json!("healthy"))], &home);
        owner.active.store(true, Ordering::SeqCst);
        let verdict = json!({ "kind": "verdict", "outcome": "expired" });
        assert_eq!(
            owner.observe("steamSignInChanged", &[verdict]),
            Forward::Yes
        );
        assert_eq!(
            sent.lock().unwrap().clone(),
            vec![(
                "steamCredentialsMissingChanged".to_string(),
                vec![json!({ "credentialsMissing": true })]
            )]
        );
    }

    /// A malformed frame is dropped with one fixed line that holds nothing from it.
    #[test]
    fn signin_dispatch_an_active_tap_drops_a_malformed_frame_with_one_fixed_line() {
        let home = FakeHome::new("signin-shell-malformed-");
        let (owner, emitter, lines) = tap_owner(&home);
        owner.active.store(true, Ordering::SeqCst);
        let bad = [
            ("gogSignInChanged", vec![json!({ "kind": "verdict" })]),
            (
                "gogSignInChanged",
                vec![json!({ "kind": "signedIn", "outcome": "healthy" })],
            ),
            (
                "nileSignInChanged",
                vec![json!({ "kind": "signedIn", "name": "secret-account-name" })],
            ),
            ("steamSignInChanged", vec![json!("secret-account-name")]),
            ("steamSignInChanged", vec![]),
            (
                "humbleSignInChanged",
                vec![
                    json!({ "isLoggedIn": true, "note": "signedIn", "userName": "secret-account-name" }),
                ],
            ),
            (
                "humbleSignInChanged",
                vec![json!({ "isLoggedIn": "yes", "note": null })],
            ),
        ];
        for (channel, args) in &bad {
            assert_eq!(owner.observe(channel, args), Forward::No, "{channel}");
        }
        assert!(owner.outcomes.snapshot().is_empty());
        assert!(emitter.0.lock().unwrap().is_empty());
        let logged = lines.all();
        assert_eq!(logged.len(), bad.len());
        assert!(logged.iter().all(|line| line == FRAME_DROPPED_LINE));
        assert!(!logged.join("\n").contains("secret-account-name"));
    }

    /// The log text holds only store names and outcome words, whatever the published payload carries.
    #[test]
    fn signin_dispatch_the_outcome_log_line_holds_labels_only() {
        let payload = json!({ "outcomes": {
            "gog": "healthy",
            "nile": "expired",
            "steam": "secret-token-value",
            "secret-account-name": "healthy"
        } });
        assert_eq!(
            outcomes_line(&[payload]),
            "sign-in outcomes: gog:healthy nile:expired"
        );
        assert_eq!(outcomes_line(&[]), "sign-in outcomes: none");
        assert_eq!(outcomes_line(&[json!("secret")]), "sign-in outcomes: none");
    }

    /// Switching on is idempotent and starts nothing inline: the pass registers on the shell's runtime, once.
    #[test]
    fn signin_dispatch_activating_twice_switches_on_once() {
        let home = FakeHome::new("signin-shell-activate-");
        let (owner, _, _) = tap_owner(&home);
        assert!(!owner.is_active());
        owner.activate(false);
        assert!(owner.is_active());
        owner.activate(false);
        assert!(owner.is_active());
        assert!(owner.outcomes.snapshot().is_empty(), "offline: no pass ran");
    }

    /// The owner is switched on from one place only: `sidecar.rs` calls `signin_dispatch::activate` once, at the READY line, and no
    /// other shell file does; the tap is called from the one place every frame passes, and the connectivity hand-off from the
    /// one place the shell forwards the sidecar's frontend messages.
    #[test]
    fn signin_dispatch_nothing_but_the_ready_line_activates_the_owner() {
        let here = include_str!("signin_dispatch.rs");
        assert!(here.contains("pub(crate) fn activate()"));
        let needle = ["signin_dispatch", "::activate"].concat();
        let sidecar = include_str!("sidecar.rs");
        assert_eq!(sidecar.matches(&needle).count(), 1);
        let ready = sidecar.find(&needle).expect("activator");
        let ready_line = sidecar.find("if trimmed == READY_SENTINEL").expect("READY");
        let next_continue =
            ready_line + sidecar[ready_line..].find("continue;").expect("end of arm");
        assert!(
            (ready_line..next_continue).contains(&ready),
            "the activator is inside the READY arm"
        );
        for (name, source) in [
            ("main.rs", include_str!("main.rs")),
            ("engine_dispatch.rs", include_str!("engine_dispatch.rs")),
            ("nile_dispatch.rs", include_str!("nile_dispatch.rs")),
            ("gog_dispatch.rs", include_str!("gog_dispatch.rs")),
            ("native_router.rs", include_str!("native_router.rs")),
        ] {
            assert!(!source.contains(&needle), "{name} calls the activator");
        }
        let engine = include_str!("engine_dispatch.rs");
        let tap = ["signin_dispatch", "::observe_frame"].concat();
        assert!(engine.contains(&tap));
        // Phase 98 plan 09: the connectivity owner calls it, once; the sidecar's `connectivity-changed` sniff is gone.
        let connectivity = ["signin_dispatch", "::observe_connectivity"].concat();
        assert_eq!(sidecar.matches(&connectivity).count(), 0);
        assert_eq!(
            include_str!("connectivity_native.rs")
                .matches(&connectivity)
                .count(),
            1
        );
    }

    /// The pass starts from the last status the shell saw: online when it saw none, and what the monitor said otherwise.
    #[test]
    fn signin_dispatch_the_first_pass_starts_from_the_last_status_seen() {
        let home = FakeHome::new("signin-shell-last-status-");
        let (owner, _, _) = tap_owner(&home);
        assert!(owner.last_online(), "none seen: online");
        owner.on_connectivity("check-online");
        assert!(!owner.last_online());
        assert!(!owner.is_active(), "a status alone switches nothing on");
        owner.on_connectivity("online");
        assert!(owner.last_online());
    }

    /// A counting Epic stub: every probe the pass runs adds one to `probes`.
    fn counting_stub(probes: Arc<Mutex<u32>>) -> Arc<dyn VerdictSource> {
        Arc::new(LegendarySource::with_calls(SourceCalls {
            logged_in: Arc::new(|| Ok(true)),
            probe: Arc::new(move || {
                *probes.lock().unwrap() += 1;
                Ok(json!("healthy"))
            }),
            abort: Arc::new(|| {}),
        }))
    }

    /// Waits (bounded) until `probes` reaches `want`.
    fn wait_for_probes(probes: &Arc<Mutex<u32>>, want: u32) -> bool {
        for _ in 0..200 {
            if *probes.lock().unwrap() >= want {
                return true;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        false
    }

    /// After activation a non-online to online edge runs one more pass; online then online runs none; an offline start runs
    /// none until the edge. (`activate` and `on_connectivity` enter the shell's own runtime, so no test runtime is needed.)
    #[test]
    fn signin_dispatch_a_connectivity_edge_runs_one_more_pass_and_a_repeat_runs_none() {
        let home = FakeHome::new("signin-shell-edge-");
        let probes = Arc::new(Mutex::new(0));
        let (owner, _, _, _, _) = owner_over(vec![counting_stub(probes.clone())], &home);
        // Offline at READY: no pass yet.
        owner.on_connectivity("offline");
        owner.activate(owner.last_online());
        assert!(owner.is_active());
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(*probes.lock().unwrap(), 0, "offline start: no pass");
        // The edge runs one.
        owner.on_connectivity("online");
        assert!(wait_for_probes(&probes, 1));
        // online -> online is no edge.
        owner.on_connectivity("online");
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(*probes.lock().unwrap(), 1, "a repeated online is no edge");
        // offline -> online is another.
        owner.on_connectivity("offline");
        owner.on_connectivity("online");
        assert!(wait_for_probes(&probes, 2));
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(*probes.lock().unwrap(), 2);
    }

    /// An online start runs the first pass (one runtime turn later), and a second activation starts no second owner.
    #[test]
    fn signin_dispatch_an_online_start_runs_one_pass_and_a_second_activation_adds_none() {
        let home = FakeHome::new("signin-shell-online-start-");
        let probes = Arc::new(Mutex::new(0));
        let (owner, _, _, _, _) = owner_over(vec![counting_stub(probes.clone())], &home);
        owner.activate(owner.last_online());
        assert!(wait_for_probes(&probes, 1));
        owner.activate(true);
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(*probes.lock().unwrap(), 1);
    }

    /// The native read answers the owner's map in the `SignInProbeOutcomeMap` shape, logs the native-path note once, takes no
    /// argument and starts no probe.
    #[test]
    fn signin_dispatch_the_native_read_answers_the_outcome_map_and_notes_once() {
        let home = FakeHome::new("signin-shell-native-read-");
        let (owner, _, _) = tap_owner(&home);
        owner
            .outcomes
            .record(SignInStore::Gog, Some(SignInProbeOutcome::Healthy));
        owner
            .outcomes
            .record(SignInStore::Nile, Some(SignInProbeOutcome::Expired));
        let noted = AtomicBool::new(false);
        let notes = Arc::new(Lines::default());
        let answer = |args: &[Value]| {
            let sink = notes.sink();
            outcomes_answer(
                owner.outcomes.snapshot(),
                &noted,
                || sink(GET_SIGN_IN_PROBE_OUTCOMES_NOTE),
                args,
            )
        };
        assert_eq!(
            answer(&[]),
            Ok(json!({ "gog": "healthy", "nile": "expired" }))
        );
        assert_eq!(
            answer(&[]),
            Ok(json!({ "gog": "healthy", "nile": "expired" }))
        );
        assert_eq!(
            notes.all(),
            vec!["getSignInProbeOutcomes answered on the native path".to_string()],
            "the note is once per boot"
        );
        // An argument is rejected before anything is read, and a rejection notes nothing.
        let fresh = AtomicBool::new(false);
        let err = outcomes_answer(Default::default(), &fresh, || panic!("noted"), &[json!(1)])
            .unwrap_err();
        assert!(err.contains("getSignInProbeOutcomes"));
        assert!(!fresh.load(Ordering::SeqCst));
        // An empty map answers `{}`.
        assert_eq!(
            outcomes_answer(Default::default(), &fresh, || {}, &[]),
            Ok(json!({}))
        );
        assert!(!owner.pass.request(), "the read never starts a probe");
    }
}
